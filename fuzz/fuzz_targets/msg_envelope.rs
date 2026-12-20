//! The Lystuvalka envelope reader (`syrnyk_msg::Envelope::decode`, В-715) and the device
//! certificate reader behind it, under any input: they never panic, and whatever they accept
//! encodes back to exactly the same bytes, so one value never has two encodings. A failure here
//! is a message a stranger could put in someone's mailbox.
#![no_main]

use libfuzzer_sys::fuzz_target;
use syrnyk_msg::{Deployment, DeviceCertificate, Envelope, IdentityPublicKey, IdentitySignature};

fuzz_target!(|data: &[u8]| {
    // The same bytes read as each structure on its own, so short inputs reach every reader.
    if let Ok(key) = IdentityPublicKey::decode(data) {
        assert_eq!(key.encode(), data, "an identity key re-encodes differently");
    }
    if let Ok(signature) = IdentitySignature::decode(data) {
        assert_eq!(
            signature.encode().unwrap(),
            data,
            "a signature re-encodes differently"
        );
    }
    let Ok(envelope) = Envelope::decode(data, Deployment::Development) else {
        return;
    };
    assert_eq!(
        envelope.encode().unwrap(),
        data,
        "an envelope re-encodes differently"
    );
    if let Ok(certificate) = DeviceCertificate::decode(envelope.payload(), Deployment::Development)
    {
        assert_eq!(
            certificate.encode().unwrap(),
            envelope.payload(),
            "a certificate re-encodes differently"
        );
    }
});
