//! Everything the window is allowed to ask for.

use mukhbir_core::{ConnectionRow, build_list};
use mukhbir_platform::{Capture, CaptureError};
use tauri::State;

pub struct SystemCapture(pub Box<dyn Capture>);

// `async` runs this away from the main thread, so a slow answer can't freeze the window.
#[tauri::command(async)]
pub fn list_connections(capture: State<'_, SystemCapture>) -> Result<Vec<ConnectionRow>, String> {
    current_connections(capture.0.as_ref()).map_err(|error| error.to_string())
}

fn current_connections(capture: &dyn Capture) -> Result<Vec<ConnectionRow>, CaptureError> {
    let connections = capture.tcp_connections()?;
    let names = capture.process_names()?;
    Ok(build_list(&connections, &names))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use mukhbir_core::{TcpConnection, TcpState};
    use mukhbir_platform::fake::FakeCapture;

    use super::*;

    #[test]
    fn joins_connections_with_app_names() {
        let capture = FakeCapture {
            connections: vec![TcpConnection {
                pid: 42,
                local: "192.0.2.10:50000".parse().unwrap(),
                remote: "203.0.113.5:443".parse().unwrap(),
                state: TcpState::Established,
            }],
            names: HashMap::from([(42, "demo.exe".to_string())]),
            broken: false,
        };
        let list = current_connections(&capture).unwrap();
        assert_eq!(list[0].app_name.as_deref(), Some("demo.exe"));
        assert_eq!(list[0].remote_ip, "203.0.113.5");
    }

    #[test]
    fn reports_a_failure_instead_of_an_empty_list() {
        let capture = FakeCapture {
            broken: true,
            ..Default::default()
        };
        assert!(current_connections(&capture).is_err());
    }
}
