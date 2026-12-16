use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::{
    fs::File,
    io::{self, Read},
    path::PathBuf,
};

#[derive(Deserialize)]
pub struct Checksum {
    pub file_path: PathBuf,
    pub expected: String,
    pub algorithm: Option<String>,
}
#[derive(Serialize)]
pub struct Verification {
    pub algorithm: String,
    pub actual: String,
    #[serde(rename = "match")]
    pub matches: bool,
    pub error: Option<String>,
}

fn hash<D: Digest>(mut f: File) -> io::Result<String> {
    let mut digest = D::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        let n = f.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    Ok(digest
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

impl Checksum {
    pub fn verify(&self) -> Verification {
        let fail = |algo: &str, msg: String| Verification {
            algorithm: algo.into(),
            actual: String::new(),
            matches: false,
            error: Some(msg),
        };
        if !self.file_path.exists() {
            return fail("", "File not found".into());
        }
        let expected = self.expected.trim().to_ascii_lowercase();
        let name=match self.algorithm.as_deref().filter(|s|!s.is_empty()){
            Some(s)=>s,
            None=>match expected.len(){
                32=>"md5",40=>"sha1",64=>"sha256",
                _=>return fail("","Unsupported expected hash length. Must be MD5 (32 chars), SHA1 (40 chars), or SHA256 (64 chars).".into()),
            }
        };
        let algorithm = name.to_ascii_lowercase();
        let calculate = match algorithm.as_str() {
            "md5" => hash::<md5::Md5>,
            "sha1" => hash::<sha1::Sha1>,
            "sha256" => hash::<sha2::Sha256>,
            _ => {
                return fail(
                    name,
                    format!("Unsupported algorithm: {name}. Supported: md5, sha1, sha256"),
                );
            }
        };
        match File::open(&self.file_path).and_then(calculate) {
            Ok(actual) => Verification {
                matches: actual == expected,
                algorithm,
                actual,
                error: None,
            },
            Err(e) => fail(&algorithm, e.to_string()),
        }
    }
}

#[test]
fn known_vectors() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), b"abc").unwrap();
    for expected in [
        "900150983CD24FB0D6963F7D28E17F72",
        "a9993e364706816aba3e25717850c26c9cd0d89d",
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    ] {
        let mut check = Checksum {
            file_path: file.path().into(),
            expected: expected.into(),
            algorithm: None,
        };
        assert!(check.verify().matches);
        check.algorithm = Some("other".into());
        assert!(check.verify().error.is_some());
    }
}
