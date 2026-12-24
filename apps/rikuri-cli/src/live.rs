//! The client's half of the Resource Resolver (S01.06): the daemon says
//! which place counts, and if that is a folder on this device, this looks at
//! it. The daemon opens no path a client names (ADR 0021 §5).

use std::path::Path;
use std::process::Command;

use rikuri_api::{ApiError, ErrorCode, Response};
use rikuri_projects::{Miss, device_name, look};
use serde_json::{Value, json};

/// What this device is called: `$RIKURI_DEVICE`, or what `uname -n` says.
fn this_device() -> Result<String, String> {
    let name = match std::env::var("RIKURI_DEVICE") {
        Ok(name) => name,
        Err(_) => {
            let said = Command::new("/usr/bin/uname").arg("-n").output();
            let said = said.map_err(|e| format!("cannot ask for this device's name: {e}"))?;
            String::from_utf8_lossy(&said.stdout).into_owned()
        }
    };
    device_name(&name)
        .map_err(|e| format!("this device's name cannot be used: {e}; set RIKURI_DEVICE"))
}

/// The parameters for a folder. One on this device is given by its real
/// path, whatever links lead to it; one elsewhere as it was typed.
pub fn folder(folder: &Path, device: Option<&str>) -> Result<Value, String> {
    let (device, folder) = match device {
        Some(d) => (d.to_owned(), folder.to_owned()),
        None => {
            let real = folder.canonicalize();
            let real = real.map_err(|e| format!("cannot find {}: {e}", folder.display()))?;
            look(&real).map_err(|e| format!("{}: {e}", real.display()))?;
            (this_device()?, real)
        }
    };
    let path = folder.to_str().ok_or("the folder's path is not text")?;
    Ok(json!({"kind": "folder", "device": device, "address": path}))
}

/// The daemon's answer to `project.resolve`, with what is there now under
/// `live`. A folder that should be here and is not is a failure: there is
/// nothing to work in, and another copy may be old.
pub fn checked(mut response: Response) -> Response {
    let Some(result) = &mut response.result else {
        return response;
    };
    let place = &result["location"];
    let live = if place["kind"] != "folder" {
        json!({"state": "not_checked", "why": "this kind of place is not looked at"})
    } else {
        match this_device() {
            Err(why) => json!({"state": "not_checked", "why": why}),
            Ok(here) if place["device"] != here.as_str() => {
                json!({"state": "on_another_device", "this_device": here})
            }
            Ok(_) => match look(Path::new(place["address"].as_str().unwrap_or_default())) {
                Ok(found) => json!({"state": "found", "git": found.git}),
                Err(miss) => return missed(&response, miss),
            },
        }
    };
    result["live"] = live;
    response
}

fn missed(response: &Response, miss: Miss) -> Response {
    let mut details = response.result.clone().unwrap_or_default();
    details["live"] = json!({"state": miss.as_str()});
    let why = format!("the project's authoritative location cannot be used: {miss}");
    let error = ApiError::new(ErrorCode::NotFound, why).with_details(details);
    Response::failure(response.request_id.clone(), error)
}
