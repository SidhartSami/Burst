use burst::{
    checksum::Checksum,
    download::{Download, Error},
    merge::Merge,
};
use serde_json::json;
use std::io;

fn main() -> Result<(), Error> {
    let input = io::stdin().lock();
    let result = match std::env::args().nth(1).as_deref() {
        Some("verify-checksum") => {
            serde_json::to_value(serde_json::from_reader::<_, Checksum>(input)?.verify())?
        }
        Some("merge") => {
            serde_json::from_reader::<_, Merge>(input)?.run()?;
            json!({"success":true})
        }
        Some("download") => json!({"bytes":serde_json::from_reader::<_,Download>(input)?.run()?}),
        _ => return Err("Usage: burst <download|merge|verify-checksum> < request.json".into()),
    };
    println!("{result}");
    Ok(())
}
