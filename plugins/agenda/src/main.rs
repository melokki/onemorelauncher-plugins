use oml_plugin_agenda::{Agenda, ID, MANIFEST, providers::CalendarProvider};
use oml_plugin_sdk::{
    PROTOCOL_VERSION,
    framing::{read_frame, write_frame},
    manifest::Manifest,
    protocol::{ErrorCode, Request, RequestMessage, Response, ResponseMessage},
};
use std::io::{self, BufRead, Write};

fn error(code: ErrorCode, message: &str) -> ResponseMessage {
    ResponseMessage::Error { code, message: message.into() }
}

fn serve(provider: impl CalendarProvider, input: &mut impl BufRead, output: &mut impl Write) -> io::Result<()> {
    Manifest::from_reader(MANIFEST.as_bytes()).map_err(io::Error::other)?;
    let mut agenda = Agenda::new(provider);
    let mut ready = false;
    let mut last_id = 0;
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
                RequestMessage::Query(query) => agenda.query(id, &query),
                RequestMessage::Invoke(invocation) => agenda.invoke(&invocation),
                RequestMessage::Cancel { target } => {
                    agenda.cancel(target);
                    ResponseMessage::Ack
                }
                RequestMessage::Shutdown => {
                    stop = true;
                    ResponseMessage::Ack
                }
                RequestMessage::Hello { .. } => {
                    stop = true;
                    error(ErrorCode::InvalidRequest, "Handshake already completed")
                }
            }
        };
        last_id = id;
        write_frame(output, &Response { id, message })?;
        if stop {
            break;
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    #[cfg(feature = "demo-calendar")]
    let provider = oml_plugin_agenda::providers::DemoProvider;
    #[cfg(not(feature = "demo-calendar"))]
    let provider = oml_plugin_agenda::providers::NativeProvider;
    serve(provider, &mut io::stdin().lock(), &mut io::stdout().lock())
}
