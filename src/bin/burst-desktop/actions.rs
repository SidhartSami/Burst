use super::{
    bt,
    jobs::{App, terminal},
    network,
};
use burst::download::Error;
use serde_json::{Value, json};

pub fn update(app: &App, id: &str, op: &str, body: &Value) -> Result<Value, Error> {
    let handle = app.find(id)?;
    let mut job = handle.lock().unwrap();
    if terminal(&job) || job["status"] == "merging" {
        return Err("Job is finishing or already stopped".into());
    }
    let mut response = json!({"status":"success"});
    match op {
        "pause" => {
            job["status"] = json!("paused");
            job["speed_combined"] = json!(0);
            job["speed_combined_mb_s"] = json!(0);
            response["status"] = json!("paused")
        }
        "resume" => {
            job["wait_for_selection"] = json!(false);
            job["status"] = json!("downloading");
            response["status"] = json!("downloading")
        }
        "cancel" => {
            job["status"] = json!("cancelled");
            response["status"] = json!("cancelled")
        }
        "boost" => {
            let active = job["boosted"] == true;
            if active {
                if let Some(previous) = job.get("_before_boost").cloned() {
                    job["interface_ips"] = previous
                }
            } else {
                job["_before_boost"] = job["interface_ips"].clone();
                job["interface_ips"] = Value::Array(
                    network::interfaces()?
                        .into_iter()
                        .map(|v| v["ip_address"].clone())
                        .collect(),
                );
            }
            job["boosted"] = json!(!active);
            response["boosted"] = json!(!active)
        }
        "interfaces" | "add_interface" | "remove_interface" | "exclude" => {
            let requested = if op == "interfaces" {
                body["interface_ips"]
                    .as_array()
                    .ok_or("Missing interface list")?
                    .clone()
            } else {
                vec![body["interface_ip"].clone()]
            };
            let mut active = job["interface_ips"].as_array().cloned().unwrap_or_default();
            for ip in &requested {
                let value = ip.as_str().ok_or("Missing IP")?;
                value.parse::<std::net::IpAddr>()?;
                if op == "remove_interface" || op == "exclude" {
                    active.retain(|x| x != ip);
                    if active.is_empty() {
                        return Err("Pause before disconnecting the last interface".into());
                    }
                    job["interfaces"][value] =
                        json!({"ip_address":value,"speed_mb_s":0,"status":"excluded"});
                } else if !active.contains(ip) {
                    active.push(ip.clone());
                    job["interfaces"][value] = Value::Null;
                }
            }
            job["interface_ips"] = json!(active);
            response["added"] = json!(requested.len());
        }
        "path" if job["type"] == "torrent" => {
            if job["wait_for_selection"] != true {
                return Err("Choose the output path before the transfer starts".into());
            }
            job["output_path"] = json!(
                body["path"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("Missing path")?
            );
        }
        "priorities" | "select-all" | "deselect-all" | "select-dir" | "deselect-dir"
            if job["type"] == "torrent" =>
        {
            response = bt::choose(&mut job, op, body)?;
        }
        _ => return Err("Unknown job action".into()),
    }
    drop(job);
    app.save()?;
    Ok(response)
}
