use oml_plugin_calculator::{Options, evaluate};
use oml_plugin_sdk::{
    PROTOCOL_VERSION,
    framing::{read_frame, write_frame},
    manifest::Manifest,
    protocol::{Action, ErrorCode, Outcome, Request, RequestMessage, Response, ResponseMessage, SearchResult},
    settings::resolve,
};
use std::io::{self, BufRead, Write};

const ID: &str = "org.onemorelauncher.calculator";
const MANIFEST: &str = include_str!("../plugin.ron");

struct Answer {
    query_id: u64,
    expression: String,
    result: String,
}

fn error(code: ErrorCode, message: impl Into<String>) -> ResponseMessage {
    ResponseMessage::Error { code, message: message.into() }
}

fn serve(input: &mut impl BufRead, output: &mut impl Write) -> io::Result<()> {
    let manifest = Manifest::from_reader(MANIFEST.as_bytes()).map_err(io::Error::other)?;
    let mut ready = false;
    let mut last_id = 0;
    let mut answer: Option<Answer> = None;
    while let Some(request) = read_frame::<Request>(input)? {
        let id = request.id;
        let mut stop = false;
        let message = if request.validate().is_err() || id <= last_id {
            stop = true;
            error(ErrorCode::InvalidRequest, "Invalid request or non-increasing ID")
        } else if !ready {
            match request.message {
                RequestMessage::Hello { protocol } if protocol == PROTOCOL_VERSION => {
                    ready = true;
                    ResponseMessage::Ready { protocol: PROTOCOL_VERSION, plugin_id: ID.into() }
                }
                RequestMessage::Hello { .. } => {
                    stop = true;
                    error(ErrorCode::UnsupportedProtocol, "Unsupported protocol")
                }
                _ => {
                    stop = true;
                    error(ErrorCode::InvalidRequest, "Handshake required")
                }
            }
        } else {
            match request.message {
                RequestMessage::Query(query) => {
                    answer = None;
                    if query.mode.is_some() || query.context.is_some() {
                        error(ErrorCode::InvalidRequest, "Calculator does not accept modes or invocation context")
                    } else if query.text.trim().is_empty() {
                        ResponseMessage::Results { items: Vec::new() }
                    } else {
                        match resolve(&manifest.settings, &query.settings).and_then(|values| Options::from_settings(&values).map_err(str::to_owned)) {
                            Err(reason) => error(ErrorCode::InvalidRequest, reason),
                            Ok(options) => match evaluate(&query.text, options) {
                                Err(reason) => error(ErrorCode::InvalidRequest, reason),
                                Ok(result) => {
                                    let expression = query.text.trim().to_owned();
                                    let item = SearchResult {
                                        id: "answer".into(),
                                        title: result.clone(),
                                        subtitle: Some(expression.clone()),
                                        preview: Some(format!("{expression} = {result}")),
                                        actions: vec![
                                            Action { id: "copy".into(), label: "Copy result".into() },
                                            Action { id: "copy-expression".into(), label: "Copy expression".into() },
                                            Action { id: "copy-equation".into(), label: "Copy equation".into() },
                                        ],
                                    };
                                    answer = Some(Answer { query_id: id, expression, result });
                                    ResponseMessage::Results { items: vec![item] }
                                }
                            },
                        }
                    }
                }
                RequestMessage::Invoke(invocation) => {
                    if answer.as_ref().is_some_and(|a| a.query_id == invocation.query_id && invocation.result_id == "answer") {
                        let a = answer.take().expect("validated answer");
                        match invocation.action_id.as_str() {
                            "copy" => ResponseMessage::Invoked { outcome: Outcome::CopyText(a.result) },
                            "copy-expression" => ResponseMessage::Invoked { outcome: Outcome::CopyText(a.expression) },
                            "copy-equation" => ResponseMessage::Invoked { outcome: Outcome::CopyText(format!("{} = {}", a.expression, a.result)) },
                            _ => error(ErrorCode::InvalidRequest, "Unknown action"),
                        }
                    } else { error(ErrorCode::StaleResult, "Query result is no longer current") }
                }
                RequestMessage::Cancel { target } => {
                    if answer.as_ref().is_some_and(|a| a.query_id == target) { answer = None; }
                    ResponseMessage::Ack
                }
                RequestMessage::Shutdown => { stop = true; ResponseMessage::Ack }
                RequestMessage::Hello { .. } => { stop = true; error(ErrorCode::InvalidRequest, "Handshake already completed") }
            }
        };
        last_id = id;
        write_frame(output, &Response { id, message })?;
        if stop { break; }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    serve(&mut io::stdin().lock(), &mut io::stdout().lock())
}

#[cfg(test)]
mod tests {
    use super::*;
    use oml_plugin_sdk::protocol::{Invocation, Query};
    use std::io::Cursor;

    fn exchange(messages: Vec<RequestMessage>) -> Vec<ResponseMessage> {
        let mut input = Vec::new();
        for (index, message) in messages.into_iter().enumerate() {
            write_frame(&mut input, &Request { id: index as u64 + 1, message }).unwrap();
        }
        let mut output = Vec::new();
        serve(&mut Cursor::new(input), &mut output).unwrap();
        let mut reader = Cursor::new(output);
        let mut responses = Vec::new();
        while let Some(response) = read_frame::<Response>(&mut reader).unwrap() {
            assert_eq!(response.id, responses.len() as u64 + 1);
            responses.push(response.message);
        }
        responses
    }
    fn query(text: &str) -> RequestMessage {
        RequestMessage::Query(Query { text: text.into(), mode: None, limit: 6, context: None, settings: Default::default(), filters: Default::default() })
    }
    fn action(query_id: u64) -> RequestMessage {
        RequestMessage::Invoke(Invocation { query_id, result_id: "answer".into(), action_id: "copy".into() })
    }
    #[test]
    fn handshake_is_required() {
        let messages = exchange(vec![query("2+2")]);
        assert!(matches!(&messages[0], ResponseMessage::Error { code: ErrorCode::InvalidRequest, .. }));
        let messages = exchange(vec![RequestMessage::Hello { protocol: 99 }]);
        assert!(matches!(&messages[0], ResponseMessage::Error { code: ErrorCode::UnsupportedProtocol, .. }));
    }
    #[test]
    fn cancelled_and_consumed_answers_cannot_be_reused() {
        let responses = exchange(vec![RequestMessage::Hello { protocol: PROTOCOL_VERSION }, query("2+2"), RequestMessage::Cancel { target: 2 }, action(2), query("3+4"), action(5), action(5), RequestMessage::Shutdown]);
        assert!(matches!(&responses[3], ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        assert_eq!(responses[5], ResponseMessage::Invoked { outcome: Outcome::CopyText("7".into()) });
        assert!(matches!(&responses[6], ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        assert_eq!(responses[7], ResponseMessage::Ack);
    }
}
