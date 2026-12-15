//! Small C ABI for desktop callers. No Rust allocation crosses the boundary.
use crate::{checksum::Checksum, merge::Merge};
use std::{panic::catch_unwind, slice};

pub fn execute(request: serde_json::Value) -> Result<Vec<u8>, crate::download::Error> {
    match request["operation"].as_str() {
        Some("history-save" | "history-clear") => {
            let path = request["path"].as_str().ok_or("Missing history path")?;
            let job = if request["operation"] == "history-save" {
                Some(
                    request
                        .get("job")
                        .filter(|j| j.is_object())
                        .ok_or("Missing history entry")?,
                )
            } else {
                None
            };
            crate::history::update(std::path::Path::new(path), job)?;
            Ok(br#"{"success":true}"#.to_vec())
        }
        Some("torrent-progress") => {
            let progress: crate::torrent::Progress = serde_json::from_value(request)?;
            Ok(serde_json::to_vec(&progress.selected_bytes()?)?)
        }
        Some("merge") => {
            serde_json::from_value::<Merge>(request)?.run()?;
            Ok(br#"{"success":true}"#.to_vec())
        }
        Some("verify-checksum") => Ok(serde_json::to_vec(
            &serde_json::from_value::<Checksum>(request)?.verify(),
        )?),
        _ => Err("Unknown operation".into()),
    }
}

/// Returns the number of result bytes, or a negative length for an error message.
/// Zero indicates a bad buffer or a panic.
///
/// # Safety
/// The caller must provide valid, disjoint input and writable output buffers
/// of the stated lengths for the entire call. Neither pointer is retained.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn burst_files_v1(
    input: *const u8,
    len: usize,
    out: *mut u8,
    capacity: usize,
) -> isize {
    if input.is_null()
        || out.is_null()
        || len > isize::MAX as usize
        || capacity > isize::MAX as usize
    {
        return 0;
    }
    catch_unwind(|| {
        let input = unsafe { slice::from_raw_parts(input, len) };
        let (sign, data) = match serde_json::from_slice(input)
            .map_err(Into::into)
            .and_then(execute)
        {
            Ok(bytes) => (1, bytes),
            Err(e) => (-1, e.to_string().into_bytes()),
        };
        if data.len() > capacity {
            return 0;
        }
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), out, data.len()) };
        sign * data.len() as isize
    })
    .unwrap_or(0)
}
