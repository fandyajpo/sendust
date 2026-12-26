//! Performance harness for the DKIM signing path (P-09).
//!
//! Run with the pinned toolchain in release mode, serially:
//!
//! ```text
//! cargo test -p sendust-core --release --test perf_dkim -- --ignored --nocapture --test-threads=1
//! ```
//!
//! Every metric prints one stable line (`metric, p50_us, p95_us, min_us, max_us,
//! iterations`) and asserts its budget from `docs/qa/performance-budget.md`, so a
//! regression fails the run. Nothing here runs in CI: shared runners are not a
//! stable measurement environment.
//!
//! The fixture key is the throwaway 1024-bit RSA key the DKIM conformance tests
//! use, so these are the floor of the signing cost, not a 2048-bit provider key.

use std::hint::black_box;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rsa::RsaPrivateKey;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs8::EncodePrivateKey;

use sendust_core::{
    Attachment, AttachmentPolicy, DkimSigner, Limits, MIB, Mailbox, OutgoingMessage, serialize_at,
};

const WARMUP: usize = 3;
const ITERATIONS: usize = 20;

/// The same throwaway 1024-bit RSA key the DKIM conformance tests use, as PKCS#1 DER.
const KEY_DER_B64: &str = "MIICXQIBAAKBgQC03ufx4VKPV3ayvt/DbXKSUaFZhHgldIUzLJDo1nJEVNjLNjsfoio1bunv7LN/BgO4c07HfDxQ1LS3VdwUKeJWQ/EO5vqlbGyhHWu0PoGFulE8dSZofA62RUg6Mo0fu7uziAUgPuMoSoS1sNfyRhoRgIvE+QeK/jYBGJ/2EgRKawIDAQABAoGBAKUsPvMECwo+HHbFmsD0TUHT7B48vB+wVgfStg7772P5e/Wv87RCunsLa/Wf2pewnWsvWg0QpmBGrzYR4aZETZ1hp+YvMGJrwCmiDvcPQUoBcYuNadmyHlmxUWNyjzKciY6cRuCvAMooPVzhtwFU1WSkSXgwRaN+LviNgXtc93ohAkEA6Ubg+xOIu/kc9OON2DfWYz/NMRdKyCiF2/Z+h3Z3LnThM8cXIwRCN0A9sBOgZkI74YKdo3olobpGbgWaWp4RewJBAMZ9MtcVA812ainWkmmN5nkbBTc2Uo8gOvpjVNj+0/6dco/3TMP4w4ArK+g7ZQ8yCO9GjvTBOgGHwiiPcnUkf9ECQQDoXZsDXmzoWPd4FCcZxlz+VfJNwRbTlFHqTnmw89c55mDhE6K/VaGjqZEJEDPJSJafRl1CFwzfMU6wj1I2i5d7AkArWikChRqBg72ISc9MsquGA/rNplW94QJAsfVUN8RBtk3RV+gyXWEF22gJnv9hpEIDUNvkZVewAeDMTxhmsYQhAkBh9lZSf2QlQh6kZGQaP6lKR9Oc9NKpxK1F5ySrEBG6wMia1X0PnPfdCodJs+NOm+UjJ6ipvTzqJrXD427tyVXi";

struct Stats {
    p50: u128,
    p95: u128,
    min: u128,
    max: u128,
}

impl Stats {
    fn report(&self, metric: &str) {
        println!(
            "{metric}, {}, {}, {}, {}, {ITERATIONS}",
            self.p50, self.p95, self.min, self.max
        );
    }

    fn assert_budget(&self, metric: &str, p50: u128, p95: u128) {
        assert!(
            self.p50 <= p50,
            "{metric}: p50 {} us exceeds the {p50} us budget",
            self.p50
        );
        assert!(
            self.p95 <= p95,
            "{metric}: p95 {} us exceeds the {p95} us budget",
            self.p95
        );
    }
}

/// Runs `op` after a discarded warm-up and returns the sorted-sample statistics.
fn measure(mut op: impl FnMut()) -> Stats {
    for _ in 0..WARMUP {
        op();
    }
    let mut samples = Vec::with_capacity(ITERATIONS);
    for _ in 0..ITERATIONS {
        let start = Instant::now();
        op();
        samples.push(start.elapsed().as_micros());
    }
    samples.sort_unstable();
    let at = |quantile: f64| {
        let index = ((samples.len() - 1) as f64 * quantile).round() as usize;
        samples[index]
    };
    Stats {
        p50: at(0.5),
        p95: at(0.95),
        min: samples[0],
        max: samples[samples.len() - 1],
    }
}

fn fixed() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

fn signer() -> DkimSigner {
    let der = STANDARD.decode(KEY_DER_B64).expect("fixture der");
    let key = RsaPrivateKey::from_pkcs1_der(&der).expect("fixture key");
    let pem = key
        .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
        .expect("fixture pem");
    DkimSigner::new("example.test", "sel1", pem.as_str()).expect("fixture signer")
}

fn message(body_len: usize) -> OutgoingMessage {
    OutgoingMessage {
        from: Mailbox::parse("Sender <sender@example.test>").expect("valid sender"),
        to: vec![Mailbox::parse("recipient@example.test").expect("valid recipient")],
        cc: Vec::new(),
        bcc: Vec::new(),
        reply_to: Vec::new(),
        subject: "Signing fixture".to_string(),
        text: Some("a".repeat(body_len)),
        html: None,
        headers: Vec::new(),
        attachments: Vec::new(),
    }
}

fn wire_of(message: &OutgoingMessage) -> Vec<u8> {
    serialize_at(
        message,
        Limits::default(),
        AttachmentPolicy::Disabled,
        fixed(),
    )
    .expect("fixture serializes")
}

fn sign_fixture(signer: &DkimSigner, wire: &[u8]) -> usize {
    let signed = signer.sign(wire, fixed()).expect("fixture signs");
    black_box(&signed);
    signed.len()
}

#[test]
#[ignore = "performance harness; run with --release --ignored"]
fn small_text_message_signing() {
    let signer = signer();
    let wire = wire_of(&message(4 * 1024));
    let signed = signer.sign(&wire, fixed()).expect("fixture signs");
    assert!(signed.starts_with(b"DKIM-Signature:"));
    assert!(signed.len() > wire.len());

    let sign = measure(|| {
        black_box(sign_fixture(&signer, &wire));
    });
    sign.report("sign.small_text");
    sign.assert_budget("sign.small_text", 10_000, 20_000);
}

#[test]
#[ignore = "performance harness; run with --release --ignored"]
fn one_mib_text_message_signing() {
    let signer = signer();
    let wire = wire_of(&message(1024 * 1024));

    let sign = measure(|| {
        black_box(sign_fixture(&signer, &wire));
    });
    sign.report("sign.1mib_text");
    sign.assert_budget("sign.1mib_text", 100_000, 200_000);
}

#[test]
#[ignore = "performance harness; run with --release --ignored"]
fn ten_mib_attachment_signing() {
    let signer = signer();
    let mut message = message(1024);
    message.attachments = vec![Attachment::Bytes {
        filename: "fixture.bin".to_string(),
        content_type: Some("application/octet-stream".to_string()),
        bytes: vec![0u8; 10 * MIB as usize],
    }];
    let wire = wire_of(&message);
    // The wire is ~13.4 MiB; the signature adds a few hundred bytes.
    assert!(wire.len() < 30 * MIB as usize, "wire {} bytes", wire.len());
    assert!(sign_fixture(&signer, &wire) > wire.len());

    let sign = measure(|| {
        black_box(sign_fixture(&signer, &wire));
    });
    sign.report("sign.10mib_attachment");
    sign.assert_budget("sign.10mib_attachment", 400_000, 800_000);
}

#[test]
#[ignore = "performance harness; run with --release --ignored"]
fn signing_scales_linearly() {
    let signer = signer();
    let small = wire_of(&message(1024 * 1024));
    let large = wire_of(&message(10 * 1024 * 1024));

    let small_time = measure(|| {
        black_box(sign_fixture(&signer, &small));
    });
    let large_time = measure(|| {
        black_box(sign_fixture(&signer, &large));
    });
    small_time.report("sign.linearity_1mib");
    large_time.report("sign.linearity_10mib");

    assert!(
        large_time.p50 <= small_time.p50.max(1) * 22,
        "signing fell more than 2.2x per 10x of body: {} us -> {} us",
        small_time.p50,
        large_time.p50
    );
}
