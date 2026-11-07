//! One job per process. No project path is accepted, and no raw document is read
//! until configured resource limits have been installed and read back.
#![forbid(unsafe_code)]
#[cfg(unix)]
fn main() {
    if let Err(error) = run() {
        eprintln!("Extraction worker: {error}");
        std::process::exit(1);
    }
}
#[cfg(not(unix))]
fn main() {
    eprintln!("Extraction worker limits are unavailable on this platform.");
    std::process::exit(1);
}
#[cfg(unix)]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use qboot_core::{
        hash::sha256_hex,
        knowledge::{
            catalogue::valid_sha256,
            extracted::{BinaryFormat, ExtractionCoverage, ExtractionOutcome},
            extractor::{
                self, BUILD, CONTROL_BYTES, ExtractionResult, Frame, PROTOCOL, RESULT_BYTES,
            },
            valid_information_id,
        },
    };
    use std::io::Read;
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    let pid = std::process::id();
    extractor::write_frame(
        &mut output,
        &Frame::Hello {
            protocol: PROTOCOL,
            pid,
            build: BUILD.into(),
        },
        CONTROL_BYTES,
    )?;
    let Frame::Configure {
        protocol,
        nonce,
        address_space,
        policy,
    } = extractor::read_frame(&mut input, CONTROL_BYTES)?
    else {
        return Err("expected limit configuration".into());
    };
    if protocol != PROTOCOL
        || !valid_information_id(&nonce)
        || address_space == 0
        || address_space > i64::MAX as u64
    {
        return Err("invalid limit configuration".into());
    }
    policy.validate()?;
    qboot_extract_worker::limits::install(address_space, &policy)?;
    extractor::write_frame(
        &mut output,
        &Frame::Ready {
            protocol: PROTOCOL,
            nonce: nonce.clone(),
            pid,
            as_soft: address_space,
            as_hard: address_space,
            cpu_soft: policy.cpu_soft,
            cpu_hard: policy.cpu_hard,
            core_soft: 0,
            core_hard: 0,
            policy_sha256: policy.sha256()?,
        },
        CONTROL_BYTES,
    )?;
    let Frame::Document {
        protocol,
        nonce: job_nonce,
        format,
        raw_sha256,
        bytes,
    } = extractor::read_frame(&mut input, CONTROL_BYTES)?
    else {
        return Err("expected a single document job".into());
    };
    if protocol != PROTOCOL
        || job_nonce != nonce
        || !valid_sha256(&raw_sha256)
        || bytes as usize > policy.raw_bytes
    {
        return Err("invalid document job".into());
    }
    let mut raw = vec![0; bytes as usize];
    input.read_exact(&mut raw)?;
    let mut trailing = [0];
    if input.read(&mut trailing)? != 0 {
        return Err("trailing job data is not allowed".into());
    }
    if sha256_hex(&raw) != raw_sha256 {
        return Err("document bytes do not match their digest".into());
    }
    let parsed = match format {
        BinaryFormat::Pdf => qboot_extract_worker::pdf::extract(&raw, &policy),
        BinaryFormat::Docx => qboot_extract_worker::docx::extract(&raw, &policy),
    };
    let result = parsed.unwrap_or_else(|error| ExtractionResult {
        raw_sha256: raw_sha256.clone(),
        format,
        outcome: ExtractionOutcome::ExtractionNeeded,
        notices: vec![error.chars().take(2048).collect()],
        units: vec![],
        coverage: ExtractionCoverage::Unknown,
    });
    let response = Frame::Result {
        protocol: PROTOCOL,
        nonce: nonce.clone(),
        result,
    };
    if extractor::encode_frame(&response, RESULT_BYTES).is_ok() {
        extractor::write_frame(&mut output, &response, RESULT_BYTES)?;
    } else {
        extractor::write_frame(
            &mut output,
            &Frame::Result {
                protocol: PROTOCOL,
                nonce,
                result: ExtractionResult {
                    raw_sha256,
                    format,
                    outcome: ExtractionOutcome::ExtractionNeeded,
                    notices: vec!["Extracted result exceeds its protocol budget.".into()],
                    units: vec![],
                    coverage: ExtractionCoverage::Unknown,
                },
            },
            RESULT_BYTES,
        )?;
    }
    Ok(())
}
