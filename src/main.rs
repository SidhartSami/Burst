use burst::download::{Download, Error};
use serde_json::{Value, json};
use std::io::{self, Write};

fn main() -> Result<(), Error> {
    let operation=std::env::args().nth(1).ok_or("Usage: burst-engine <download|merge|verify-checksum|history-save|history-clear> < request.json")?;
    let mut payload: Value = serde_json::from_reader(io::stdin().lock())?;
    let result = if operation == "download" {
        let size = serde_json::from_value::<Download>(payload)?.run()?;
        serde_json::to_vec(&json!({"bytes":size}))?
    } else {
        payload
            .as_object_mut()
            .ok_or("Expected JSON object")?
            .insert("operation".into(), Value::String(operation));
        burst::execute(payload)?
    };
    io::stdout().lock().write_all(&result)?;
    Ok(())
}
