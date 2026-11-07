//! Local-Qwen implementation; independently reviewed before integration.
use crate::hash::sha256_hex;
use crate::knowledge::catalogue::valid_sha256;

pub fn typed_input_evidence_version(
    source_id: &str,
    input_event_id: &str,
    receipt_id: &str,
    content_version: &str,
    answer_binding_sha256: Option<&str>,
) -> Option<String> {
    if !valid_sha256(source_id)
        || !valid_sha256(input_event_id)
        || !valid_sha256(receipt_id)
        || !valid_sha256(content_version)
    {
        return None;
    }

    if let Some(binding) = answer_binding_sha256
        && !valid_sha256(binding)
    {
        return None;
    }

    let tuple = (
        "qboot-typed-input-evidence-v1",
        source_id,
        input_event_id,
        receipt_id,
        content_version,
        answer_binding_sha256,
    );

    let bytes = serde_json::to_vec(&tuple).ok()?;
    Some(sha256_hex(&bytes))
}

#[cfg(test)]
mod tests {
    use super::typed_input_evidence_version;

    fn digests() -> [String; 4] {
        [
            "0".repeat(64),
            "1".repeat(64),
            "2".repeat(64),
            "a".repeat(64),
        ]
    }

    #[test]
    fn independent_known_sha256_json_tuple_vectors() {
        let d = digests();
        assert_eq!(
            typed_input_evidence_version(&d[0], &d[1], &d[2], &d[3], None).as_deref(),
            Some("5322ff1c49b0345cc6f3acd31344331a1e3349e9b89a35b685a3f79f80eb4d71")
        );
        let binding = "f".repeat(64);
        assert_eq!(
            typed_input_evidence_version(&d[0], &d[1], &d[2], &d[3], Some(&binding)).as_deref(),
            Some("9d8e8306274a0cb2d75bdaa51c04c0ff7c7047453b299ab09e9ef045cfb86912")
        );
    }

    #[test]
    fn independent_binds_each_field_and_optional_presence() {
        let d = digests();
        let baseline = typed_input_evidence_version(&d[0], &d[1], &d[2], &d[3], None)
            .expect("known valid digests");
        for index in 0..4 {
            let mut changed = d.clone();
            changed[index] = "b".repeat(64);
            let version = typed_input_evidence_version(
                &changed[0],
                &changed[1],
                &changed[2],
                &changed[3],
                None,
            )
            .expect("changed valid digest");
            assert_ne!(version, baseline, "field {index} was ignored");
        }
        let binding_a = "0".repeat(64);
        let binding_b = "f".repeat(64);
        let a = typed_input_evidence_version(&d[0], &d[1], &d[2], &d[3], Some(&binding_a));
        let b = typed_input_evidence_version(&d[0], &d[1], &d[2], &d[3], Some(&binding_b));
        assert_ne!(a, b);
        assert_ne!(a.as_deref(), Some(baseline.as_str()));
    }

    #[test]
    fn independent_rejects_invalid_required_and_optional_digests() {
        let d = digests();
        for invalid in [
            String::new(),
            "0".repeat(63),
            "0".repeat(65),
            "A".repeat(64),
            "g".repeat(64),
            "é".repeat(32),
            " ".repeat(64),
            format!("{} ", "0".repeat(63)),
            format!("\t{}", "0".repeat(63)),
            format!("{}\0", "0".repeat(63)),
            format!("{}\n", "0".repeat(64)),
        ] {
            for index in 0..4 {
                let mut values = d.clone();
                values[index] = invalid.clone();
                assert_eq!(
                    typed_input_evidence_version(
                        &values[0], &values[1], &values[2], &values[3], None
                    ),
                    None,
                    "invalid required field {index}"
                );
            }
            assert_eq!(
                typed_input_evidence_version(&d[0], &d[1], &d[2], &d[3], Some(&invalid)),
                None,
                "invalid optional digest"
            );
        }
    }

    #[test]
    fn independent_accepts_full_lowercase_hex_alphabet() {
        let digest = "0123456789abcdef".repeat(4);
        let version =
            typed_input_evidence_version(&digest, &digest, &digest, &digest, Some(&digest))
                .expect("all lowercase hex classes");
        assert_eq!(version.len(), 64);
        assert!(version.bytes().all(|b| b"0123456789abcdef".contains(&b)));
    }
}
