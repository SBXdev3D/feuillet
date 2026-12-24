//! Digital signatures (PAdES): signing with a digital ID (a PKCS#12 file
//! holding a private key and its certificate), creating a self-signed digital
//! ID, and checking the signatures in a file.
//!
//! A signature is a CMS SignedData over the whole file except the hole its
//! own value sits in, written as an incremental update so earlier signatures
//! stay valid. Signed attributes follow PAdES baseline B-B: content type,
//! message digest and the signing certificate; the signing time goes in the
//! signature dictionary's /M.
//!
//! Checking covers the file's integrity and the signature itself, not trust:
//! certificates are not checked against trusted authorities or for
//! revocation.

use std::collections::BTreeMap;
use std::str::FromStr;

use cms::cert::{CertificateChoices, IssuerAndSerialNumber};
use cms::content_info::{CmsVersion, ContentInfo};
use cms::signed_data::{
    CertificateSet, EncapsulatedContentInfo, SignedData, SignerIdentifier, SignerInfo, SignerInfos,
};
use der::asn1::{ObjectIdentifier as Oid, OctetString, SetOfVec};
use der::{Any, Decode, Encode, Sequence};
use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat};
use p12_keystore::{KeyStore, KeyStoreEntry, Pkcs12ImportPolicy};
use serde::{Deserialize, Serialize};
use sha2::Digest;
use x509_cert::Certificate;
use x509_cert::attr::Attribute;
use x509_cert::spki::{AlgorithmIdentifierOwned, EncodePublicKey};

use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::geometry::{PageGeometry, Rect, ViewRect};
use crate::incremental;

const ID_DATA: Oid = Oid::new_unwrap("1.2.840.113549.1.7.1");
const ID_SIGNED_DATA: Oid = Oid::new_unwrap("1.2.840.113549.1.7.2");
const ID_CONTENT_TYPE: Oid = Oid::new_unwrap("1.2.840.113549.1.9.3");
const ID_MESSAGE_DIGEST: Oid = Oid::new_unwrap("1.2.840.113549.1.9.4");
const ID_SIGNING_TIME: Oid = Oid::new_unwrap("1.2.840.113549.1.9.5");
const ID_SIGNING_CERT_V2: Oid = Oid::new_unwrap("1.2.840.113549.1.9.16.2.47");
const SHA1: Oid = Oid::new_unwrap("1.3.14.3.2.26");
const SHA256: Oid = Oid::new_unwrap("2.16.840.1.101.3.4.2.1");
const SHA384: Oid = Oid::new_unwrap("2.16.840.1.101.3.4.2.2");
const SHA512: Oid = Oid::new_unwrap("2.16.840.1.101.3.4.2.3");
const RSA: Oid = Oid::new_unwrap("1.2.840.113549.1.1.1");
const RSA_SHA1: Oid = Oid::new_unwrap("1.2.840.113549.1.1.5");
const RSA_SHA256: Oid = Oid::new_unwrap("1.2.840.113549.1.1.11");
const RSA_SHA384: Oid = Oid::new_unwrap("1.2.840.113549.1.1.12");
const RSA_SHA512: Oid = Oid::new_unwrap("1.2.840.113549.1.1.13");
const EC_PUBLIC_KEY: Oid = Oid::new_unwrap("1.2.840.10045.2.1");
const ECDSA_SHA256: Oid = Oid::new_unwrap("1.2.840.10045.4.3.2");
const ECDSA_SHA384: Oid = Oid::new_unwrap("1.2.840.10045.4.3.3");
const ECDSA_SHA512: Oid = Oid::new_unwrap("1.2.840.10045.4.3.4");
const P256: Oid = Oid::new_unwrap("1.2.840.10045.3.1.7");
const P384: Oid = Oid::new_unwrap("1.3.132.0.34");

/// ESS `SigningCertificateV2` (RFC 5035), with the hash algorithm left at
/// its default, SHA-256.
#[derive(Sequence)]
struct SigningCertificateV2 {
    certs: Vec<EssCertIdV2>,
}

#[derive(Sequence)]
struct EssCertIdV2 {
    cert_hash: OctetString,
}

enum Key {
    Rsa(Box<rsa::PrivateKey>),
    P256(p256::ecdsa::SigningKey),
    P384(p384::ecdsa::SigningKey),
}

/// A private key and its certificate chain, signer first.
pub struct DigitalId {
    key: Key,
    chain: Vec<Certificate>,
}

/// What a digital ID says about its owner.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdSummary {
    pub name: String,
    pub issuer: String,
    pub email: Option<String>,
    /// ISO 8601.
    pub valid_until: String,
    pub self_signed: bool,
}

/// Where and why to sign.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignOptions {
    pub page: u32,
    /// The visible signature's box on the page as shown; none for an
    /// invisible signature.
    pub rect: Option<ViewRect>,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub contact: Option<String>,
    /// The visible signature's wording in the interface's language; English
    /// when absent, or when a line would not fit the appearance's WinAnsi
    /// font.
    #[serde(default)]
    pub labels: Option<SignLabels>,
}

/// Lines of the visible signature, with `{name}`, `{date}` and `{reason}`
/// filled in by the engine.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignLabels {
    pub signed_by: String,
    pub date: String,
    pub reason: String,
}

impl Default for SignLabels {
    fn default() -> Self {
        SignLabels {
            signed_by: "Digitally signed by {name}".into(),
            date: "Date: {date}".into(),
            reason: "Reason: {reason}".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SignatureStatus {
    /// The signed part of the file is unchanged and the signature matches
    /// the certificate's key.
    Valid,
    /// The file was altered within the signed part, or the signature does
    /// not match.
    Invalid,
    /// The signature could not be checked: an unsupported format or
    /// algorithm, or unreadable data.
    Unknown,
}

/// One signature found in a file.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureInfo {
    pub field: String,
    /// Where the signature's box is, if it is on a page.
    pub page: Option<u32>,
    pub status: SignatureStatus,
    /// Why the status is not `Valid`.
    pub problem: Option<String>,
    pub signer: Option<String>,
    pub issuer: Option<String>,
    pub self_signed: bool,
    /// ISO 8601, from the signature dictionary.
    pub time: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub contact: Option<String>,
    /// The signature's /SubFilter.
    pub format: String,
    /// Whether the file was changed or signed again after this signature.
    /// The signed revision is still intact when the status is `Valid`.
    pub changed_after: bool,
    /// Whether the signing certificate was outside its validity period at
    /// the signing time.
    pub certificate_expired: bool,
}

// ---- Digital IDs -------------------------------------------------------------

impl DigitalId {
    /// Reads a PKCS#12 (.p12 or .pfx) file.
    pub fn from_pkcs12(bytes: &[u8], password: &str) -> Result<DigitalId> {
        let store = KeyStore::from_pkcs12(bytes, password, Pkcs12ImportPolicy::Relaxed).map_err(|e| {
            let msg = e.to_string().to_lowercase();
            if msg.contains("mac")
                || msg.contains("password")
                || msg.contains("decrypt")
                || msg.contains("pad")
            {
                Error::InvalidRequest("the password is wrong for this digital ID".into())
            } else {
                Error::InvalidRequest(format!("this is not a digital ID file (.p12 or .pfx): {e}"))
            }
        })?;
        let mut loose: Vec<Certificate> = Vec::new();
        let mut found = None;
        for (_, entry) in store.entries() {
            match entry {
                KeyStoreEntry::PrivateKeyChain(chain) if found.is_none() => {
                    let key = parse_key(chain.key().as_der())?;
                    let certs = chain
                        .certs()
                        .iter()
                        .filter_map(|c| Certificate::from_der(c.as_der()).ok())
                        .collect::<Vec<_>>();
                    found = Some((key, certs));
                }
                KeyStoreEntry::Certificate(c) => loose.extend(Certificate::from_der(c.as_der()).ok()),
                _ => {}
            }
        }
        let (key, mut certs) =
            found.ok_or_else(|| Error::InvalidRequest("this digital ID file holds no private key".into()))?;
        certs.extend(loose);
        // The signer's certificate is the one whose key is this key.
        let public = public_key_der(&key)?;
        let at = certs
            .iter()
            .position(|c| {
                c.tbs_certificate().subject_public_key_info().to_der().ok().as_deref() == Some(&public[..])
            })
            .ok_or_else(|| Error::InvalidRequest("this digital ID has no certificate for its key".into()))?;
        let signer = certs.remove(at);
        let mut chain = vec![signer];
        chain.extend(certs);
        Ok(DigitalId { key, chain })
    }

    /// A new self-signed digital ID for `name`, as a PKCS#12 file protected
    /// by `password`. Valid for five years.
    pub fn create(name: &str, email: Option<&str>, password: &str) -> Result<Vec<u8>> {
        use x509_cert::builder::{Builder, CertificateBuilder};
        use x509_cert::ext::pkix::{BasicConstraints, KeyUsage, KeyUsages, SubjectKeyIdentifier};

        let name = name.trim();
        if name.is_empty() {
            return Err(Error::InvalidRequest("a digital ID needs a name".into()));
        }
        if password.is_empty() {
            return Err(Error::InvalidRequest("a digital ID needs a password".into()));
        }
        let key: rsa::PrivateKey = rsa::Generate::generate();
        let signer = rsa::pkcs1v15::SigningKey::<sha2::Sha256>::new(key.clone());
        let mut subject = format!("CN={}", rfc4514(name));
        if let Some(email) = email.map(str::trim).filter(|e| !e.is_empty()) {
            subject = format!("{subject},1.2.840.113549.1.9.1={}", rfc4514(email));
        }
        let subject = x509_cert::name::Name::from_str(&subject).map_err(der_err)?;
        let spki = x509_cert::spki::SubjectPublicKeyInfoOwned::from_key(&key.to_public_key())
            .map_err(|e| Error::InvalidRequest(format!("could not encode the key: {e}")))?;
        let mut serial = [0u8; 16];
        getrandom::fill(&mut serial).map_err(|e| Error::InvalidRequest(format!("no randomness: {e}")))?;
        serial[0] &= 0x7f;
        let serial = x509_cert::serial_number::SerialNumber::new(&serial).map_err(der_err)?;
        let validity = x509_cert::time::Validity::from_now(std::time::Duration::from_secs(5 * 365 * 86_400))
            .map_err(der_err)?;
        let profile = SelfSigned { subject };
        let mut builder =
            CertificateBuilder::new(profile, serial, validity, spki.clone()).map_err(build_err)?;
        builder
            .add_extension(&BasicConstraints { ca: false, path_len_constraint: None })
            .map_err(build_err)?;
        builder
            .add_extension(&KeyUsage(KeyUsages::DigitalSignature | KeyUsages::NonRepudiation))
            .map_err(build_err)?;
        let ski = sha1::Sha1::digest(spki.subject_public_key.raw_bytes());
        builder
            .add_extension(&SubjectKeyIdentifier(OctetString::new(ski.to_vec()).map_err(der_err)?))
            .map_err(build_err)?;
        let cert = builder.build::<_, rsa::pkcs1v15::Signature>(&signer).map_err(build_err)?;

        use rsa::pkcs8::EncodePrivateKey;
        let key_der = key
            .to_pkcs8_der()
            .map_err(|e| Error::InvalidRequest(format!("could not encode the key: {e}")))?;
        let p12_key = p12_keystore::PrivateKey::from_der(key_der.as_bytes())
            .map_err(|e| Error::InvalidRequest(format!("could not encode the key: {e}")))?;
        let p12_cert = p12_keystore::Certificate::from_der(&cert.to_der().map_err(der_err)?)
            .map_err(|e| Error::InvalidRequest(format!("could not encode the certificate: {e}")))?;
        let local_id = sha1::Sha1::digest(p12_cert.as_der()).to_vec();
        let mut store = KeyStore::new();
        store.add_entry(
            name,
            KeyStoreEntry::PrivateKeyChain(p12_keystore::PrivateKeyChain::new(local_id, p12_key, [p12_cert])),
        );
        store
            .writer(password)
            .write()
            .map_err(|e| Error::InvalidRequest(format!("could not write the digital ID: {e}")))
    }

    pub fn summary(&self) -> IdSummary {
        let cert = &self.chain[0];
        let tbs = cert.tbs_certificate();
        IdSummary {
            name: display_name(tbs.subject()),
            issuer: display_name(tbs.issuer()),
            email: email_of(tbs.subject()),
            valid_until: iso(tbs.validity().not_after.to_unix_duration().as_secs() as i64),
            self_signed: tbs.subject() == tbs.issuer(),
        }
    }

    fn digest_oid(&self) -> Oid {
        match self.key {
            Key::P384(_) => SHA384,
            _ => SHA256,
        }
    }

    fn signature_algorithm(&self) -> AlgorithmIdentifierOwned {
        match self.key {
            Key::Rsa(_) => AlgorithmIdentifierOwned { oid: RSA, parameters: Some(Any::null()) },
            Key::P256(_) => AlgorithmIdentifierOwned { oid: ECDSA_SHA256, parameters: None },
            Key::P384(_) => AlgorithmIdentifierOwned { oid: ECDSA_SHA384, parameters: None },
        }
    }

    fn sign_prehash(&self, hash: &[u8]) -> Result<Vec<u8>> {
        use signature::hazmat::PrehashSigner;
        let failed = |e: &dyn std::fmt::Display| Error::InvalidRequest(format!("could not sign: {e}"));
        match &self.key {
            Key::Rsa(k) => k.pkcs1v15_sign_prehash::<sha2::Sha256>(hash).map_err(|e| failed(&e)),
            Key::P256(k) => {
                let s: p256::ecdsa::Signature = k.sign_prehash(hash).map_err(|e| failed(&e))?;
                Ok(s.to_der().as_bytes().to_vec())
            }
            Key::P384(k) => {
                let s: p384::ecdsa::Signature = k.sign_prehash(hash).map_err(|e| failed(&e))?;
                Ok(s.to_der().as_bytes().to_vec())
            }
        }
    }

    /// The CMS SignedData for a file whose signed bytes hash to `digest`.
    fn cms(&self, digest: &[u8]) -> Result<Vec<u8>> {
        let signer = &self.chain[0];
        let digest_alg = AlgorithmIdentifierOwned { oid: self.digest_oid(), parameters: None };
        let cert_hash = sha2::Sha256::digest(signer.to_der().map_err(der_err)?);
        let ess = SigningCertificateV2 { certs: vec![EssCertIdV2 { cert_hash: octets(&cert_hash)? }] };
        let attrs: SetOfVec<Attribute> = SetOfVec::try_from(vec![
            attribute(ID_CONTENT_TYPE, Any::encode_from(&ID_DATA).map_err(der_err)?)?,
            attribute(ID_MESSAGE_DIGEST, Any::encode_from(&octets(digest)?).map_err(der_err)?)?,
            attribute(ID_SIGNING_CERT_V2, Any::encode_from(&ess).map_err(der_err)?)?,
        ])
        .map_err(der_err)?;
        let signed = attrs.to_der().map_err(der_err)?;
        let signature = self.sign_prehash(&hash(self.digest_oid(), &[&signed]).expect("supported"))?;
        let info = SignerInfo {
            version: CmsVersion::V1,
            sid: SignerIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
                issuer: signer.tbs_certificate().issuer().clone(),
                serial_number: signer.tbs_certificate().serial_number().clone(),
            }),
            digest_alg: digest_alg.clone(),
            signed_attrs: Some(attrs),
            signature_algorithm: self.signature_algorithm(),
            signature: octets(&signature)?,
            unsigned_attrs: None,
        };
        let certs = self.chain.iter().cloned().map(CertificateChoices::Certificate).collect::<Vec<_>>();
        let data = SignedData {
            version: CmsVersion::V1,
            digest_algorithms: SetOfVec::try_from(vec![digest_alg]).map_err(der_err)?,
            encap_content_info: EncapsulatedContentInfo { econtent_type: ID_DATA, econtent: None },
            certificates: Some(CertificateSet(SetOfVec::try_from(certs).map_err(der_err)?)),
            crls: None,
            signer_infos: SignerInfos(SetOfVec::try_from(vec![info]).map_err(der_err)?),
        };
        let content =
            ContentInfo { content_type: ID_SIGNED_DATA, content: Any::encode_from(&data).map_err(der_err)? };
        content.to_der().map_err(der_err)
    }
}

struct SelfSigned {
    subject: x509_cert::name::Name,
}

impl x509_cert::builder::profile::BuilderProfile for SelfSigned {
    fn get_issuer(&self, subject: &x509_cert::name::Name) -> x509_cert::name::Name {
        subject.clone()
    }

    fn get_subject(&self) -> x509_cert::name::Name {
        self.subject.clone()
    }

    fn build_extensions(
        &self,
        _spk: x509_cert::spki::SubjectPublicKeyInfoRef<'_>,
        _issuer_spk: x509_cert::spki::SubjectPublicKeyInfoRef<'_>,
        _tbs: &x509_cert::TbsCertificate,
    ) -> x509_cert::builder::Result<Vec<x509_cert::ext::Extension>> {
        Ok(Vec::new())
    }
}

fn parse_key(pkcs8: &[u8]) -> Result<Key> {
    use p256::pkcs8::DecodePrivateKey;
    if let Ok(k) = <rsa::PrivateKey as rsa::pkcs8::DecodePrivateKey>::from_pkcs8_der(pkcs8) {
        return Ok(Key::Rsa(Box::new(k)));
    }
    if let Ok(k) = p256::SecretKey::from_pkcs8_der(pkcs8) {
        return Ok(Key::P256(k.into()));
    }
    if let Ok(k) = p384::SecretKey::from_pkcs8_der(pkcs8) {
        return Ok(Key::P384(k.into()));
    }
    Err(Error::InvalidRequest(
        "this digital ID's key type is not supported (RSA, P-256 and P-384 are)".into(),
    ))
}

fn public_key_der(key: &Key) -> Result<Vec<u8>> {
    let der = match key {
        Key::Rsa(k) => k.to_public_key().to_public_key_der(),
        Key::P256(k) => k.verifying_key().to_public_key_der(),
        Key::P384(k) => k.verifying_key().to_public_key_der(),
    };
    der.map(|d| d.into_vec()).map_err(|e| Error::InvalidRequest(format!("could not read the key: {e}")))
}

// ---- Signing -----------------------------------------------------------------

impl Engine {
    /// The document signed with `id`, as the bytes of a new file. The
    /// document itself is left as it is.
    pub fn sign(&self, doc: DocId, id: &DigitalId, options: SignOptions) -> Result<Vec<u8>> {
        let geometry = match options.rect {
            Some(_) => Some(self.page_geometry(doc, options.page)?),
            None => None,
        };
        let base = self.to_bytes(doc)?;
        let place = options.rect.zip(geometry).map(|(r, g)| (pdf_rect(&g, &r), g.rotation));
        sign_pdf(&base, id, &options, place, &crate::ffi::pdf_date_now())
    }

    /// The digital signatures in the document's file, checked.
    pub fn signatures(&self, doc: DocId) -> Result<Vec<SignatureInfo>> {
        let base = self.call(move |ws| Ok(ws.doc(doc)?.signed_base.clone()))?;
        Ok(base.map(|b| verify_pdf(&b)).unwrap_or_default())
    }
}

fn pdf_rect(g: &PageGeometry, r: &ViewRect) -> Rect {
    let (x0, y0) = g.to_pdf(r.x, r.y);
    let (x1, y1) = g.to_pdf(r.x + r.width, r.y + r.height);
    Rect { left: x0, bottom: y0, right: x1, top: y1 }.normalized()
}

/// `base` with a signature by `id` appended.
fn sign_pdf(
    base: &[u8],
    id: &DigitalId,
    options: &SignOptions,
    place: Option<(Rect, u16)>,
    now: &str,
) -> Result<Vec<u8>> {
    let doc = crate::lowlevel::load(base, None)?;
    if doc.trailer.get(b"Encrypt").is_ok() {
        return Err(Error::InvalidRequest(
            "encrypted documents cannot be signed; remove the password first".into(),
        ));
    }
    let page_id = crate::lowlevel::page_id(&doc, options.page)?;
    let root_id = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(crate::lowlevel::low)?;
    let mut catalog = doc.get_dictionary(root_id).map_err(crate::lowlevel::low)?.clone();
    let mut changed: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut next = doc.max_id.max(doc.trailer.get(b"Size").and_then(Object::as_i64).unwrap_or(0) as u32);
    let mut new_id = || {
        next += 1;
        (next, 0)
    };
    let sig_id = new_id();
    let field_id = new_id();

    // The form, and a name no other field has.
    let (acro_id, mut acro) = match catalog.get(b"AcroForm") {
        Ok(Object::Reference(r)) => (Some(*r), doc.get_dictionary(*r).map_err(crate::lowlevel::low)?.clone()),
        Ok(Object::Dictionary(d)) => (None, d.clone()),
        _ => (None, Dictionary::new()),
    };
    let (fields_id, mut fields) = match acro.get(b"Fields") {
        Ok(Object::Reference(r)) => {
            (Some(*r), doc.get_object(*r).and_then(Object::as_array).cloned().unwrap_or_default())
        }
        Ok(Object::Array(a)) => (None, a.clone()),
        _ => (None, Vec::new()),
    };
    let names: Vec<Vec<u8>> = fields
        .iter()
        .filter_map(|f| f.as_reference().ok().and_then(|r| doc.get_dictionary(r).ok()))
        .filter_map(|d| d.get(b"T").ok().and_then(|t| t.as_str().ok()).map(<[u8]>::to_vec))
        .collect();
    let name = (1..)
        .map(|n| format!("Signature{n}"))
        .find(|n| !names.contains(&n.as_bytes().to_vec()))
        .expect("free");

    // The signature dictionary, with room for the signature itself.
    let summary = id.summary();
    let reserve = id.cms(&vec![0u8; if id.digest_oid() == SHA384 { 48 } else { 32 }])?.len() + 256;
    let mut sig = Dictionary::new();
    sig.set("Type", Object::Name(b"Sig".to_vec()));
    sig.set("Filter", Object::Name(b"Adobe.PPKLite".to_vec()));
    sig.set("SubFilter", Object::Name(b"ETSI.CAdES.detached".to_vec()));
    sig.set(
        "ByteRange",
        Object::Array(vec![0.into(), PLACEHOLDER.into(), PLACEHOLDER.into(), PLACEHOLDER.into()]),
    );
    sig.set("Contents", Object::String(vec![0; reserve], StringFormat::Hexadecimal));
    sig.set("M", Object::String(now.as_bytes().to_vec(), StringFormat::Literal));
    sig.set("Name", crate::bookmarks::text_string(&summary.name));
    for (key, value) in
        [("Reason", &options.reason), ("Location", &options.location), ("ContactInfo", &options.contact)]
    {
        if let Some(v) = value.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            sig.set(key, crate::bookmarks::text_string(v));
        }
    }
    let mut app = Dictionary::new();
    app.set("Name", Object::Name(b"Feuillet".to_vec()));
    let mut build = Dictionary::new();
    build.set("App", Object::Dictionary(app));
    sig.set("Prop_Build", Object::Dictionary(build));
    changed.insert(sig_id, Object::Dictionary(sig));

    // The field and its widget, in one dictionary.
    let mut field = Dictionary::new();
    field.set("Type", Object::Name(b"Annot".to_vec()));
    field.set("Subtype", Object::Name(b"Widget".to_vec()));
    field.set("FT", Object::Name(b"Sig".to_vec()));
    field.set("T", Object::String(name.into_bytes(), StringFormat::Literal));
    field.set("V", Object::Reference(sig_id));
    field.set("P", Object::Reference(page_id));
    field.set("F", Object::Integer(132)); // print, locked
    match place {
        Some((rect, rotation)) => {
            field.set(
                "Rect",
                Object::Array([rect.left, rect.bottom, rect.right, rect.top].map(Object::Real).to_vec()),
            );
            let font_id = new_id();
            let ap_id = new_id();
            let mut font = Dictionary::new();
            font.set("Type", Object::Name(b"Font".to_vec()));
            font.set("Subtype", Object::Name(b"Type1".to_vec()));
            font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
            font.set("Encoding", Object::Name(b"WinAnsiEncoding".to_vec()));
            changed.insert(font_id, Object::Dictionary(font));
            changed.insert(
                ap_id,
                appearance(
                    &rect,
                    rotation,
                    &summary.name,
                    now,
                    options.reason.as_deref(),
                    options.labels.as_ref(),
                    font_id,
                ),
            );
            let mut ap = Dictionary::new();
            ap.set("N", Object::Reference(ap_id));
            field.set("AP", Object::Dictionary(ap));
        }
        None => field.set("Rect", Object::Array(vec![0.into(), 0.into(), 0.into(), 0.into()])),
    }
    changed.insert(field_id, Object::Dictionary(field));

    // On the page.
    let mut page = doc.get_dictionary(page_id).map_err(crate::lowlevel::low)?.clone();
    match page.get(b"Annots") {
        Ok(Object::Reference(r)) => {
            let mut annots = doc.get_object(*r).and_then(Object::as_array).cloned().unwrap_or_default();
            annots.push(Object::Reference(field_id));
            changed.insert(*r, Object::Array(annots));
        }
        Ok(Object::Array(a)) => {
            let mut annots = a.clone();
            annots.push(Object::Reference(field_id));
            page.set("Annots", Object::Array(annots));
            changed.insert(page_id, Object::Dictionary(page));
        }
        _ => {
            page.set("Annots", Object::Array(vec![Object::Reference(field_id)]));
            changed.insert(page_id, Object::Dictionary(page));
        }
    }

    // In the form.
    fields.push(Object::Reference(field_id));
    match fields_id {
        Some(r) => {
            changed.insert(r, Object::Array(fields));
        }
        None => acro.set("Fields", Object::Array(fields)),
    }
    acro.set("SigFlags", Object::Integer(3));
    match acro_id {
        Some(r) => {
            changed.insert(r, Object::Dictionary(acro));
        }
        None => {
            catalog.set("AcroForm", Object::Dictionary(acro));
            changed.insert(root_id, Object::Dictionary(catalog));
        }
    }

    let appended = incremental::append(base, &doc, &changed, None, None)?;
    let mut out = appended.bytes;
    let start = appended.offsets[&sig_id];
    let end = appended.offsets.range((sig_id.0 + 1, 0)..).map(|(_, &at)| at).min().unwrap_or(out.len());
    fill_signature(&mut out, start, end, id)?;
    Ok(out)
}

const PLACEHOLDER: i64 = 9_999_999_999;

/// Writes the byte range and the signature into the signature dictionary
/// written between `start` and `end`.
fn fill_signature(out: &mut [u8], start: usize, end: usize, id: &DigitalId) -> Result<()> {
    let find = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).position(|w| w == needle);
    let region = &out[start..end];
    let range_text = format!("[0 {PLACEHOLDER} {PLACEHOLDER} {PLACEHOLDER}]");
    let range_at =
        start + find(region, range_text.as_bytes()).ok_or_else(|| Error::Pdfium("no byte range".into()))?;
    let open = start
        + find(region, b"/Contents <").ok_or_else(|| Error::Pdfium("no signature contents".into()))?
        + 10;
    let close = open
        + out[open..].iter().position(|&b| b == b'>').ok_or_else(|| Error::Pdfium("bad contents".into()))?;
    let after = close + 1;
    let ranges = [0, open, after, out.len() - after];
    let mut text = format!("[{} {} {} {}", ranges[0], ranges[1], ranges[2], ranges[3]).into_bytes();
    if text.len() >= range_text.len() {
        return Err(Error::Pdfium("the file is too large to sign".into()));
    }
    text.resize(range_text.len() - 1, b' ');
    text.push(b']');
    out[range_at..range_at + text.len()].copy_from_slice(&text);

    let digest = hash(id.digest_oid(), &[&out[..open], &out[after..]]).expect("supported");
    let cms = id.cms(&digest)?;
    let room = (close - open - 1) / 2;
    if cms.len() > room {
        return Err(Error::Pdfium("the signature does not fit its reserved space".into()));
    }
    for (i, b) in cms.iter().enumerate() {
        out[open + 1 + 2 * i..open + 3 + 2 * i].copy_from_slice(format!("{b:02X}").as_bytes());
    }
    Ok(())
}

/// The visible signature's appearance: who signed and when, upright as the
/// page is shown.
fn appearance(
    rect: &Rect,
    rotation: u16,
    name: &str,
    now: &str,
    reason: Option<&str>,
    labels: Option<&SignLabels>,
    font: ObjectId,
) -> Object {
    let (w, h) = (rect.right - rect.left, rect.top - rect.bottom);
    let (w, h) = if rotation % 180 == 90 { (h, w) } else { (w, h) };
    let date = crate::document::parse_pdf_date(now)
        .map(|d| format!("{} {} UTC", &d[..10], &d[11..16]))
        .unwrap_or_default();
    let lines_in = |l: &SignLabels| {
        let mut lines = vec![l.signed_by.replace("{name}", name), l.date.replace("{date}", &date)];
        if let Some(r) = reason.map(str::trim).filter(|r| !r.is_empty()) {
            lines.push(l.reason.replace("{reason}", r));
        }
        lines
    };
    // The wording falls back to English when the translation needs
    // characters the WinAnsi font lacks; the name and reason are as typed.
    let english = SignLabels::default();
    let lines = match labels {
        Some(l) if [&l.signed_by, &l.date, &l.reason].iter().all(|s| in_win_ansi(s)) => lines_in(l),
        _ => lines_in(&english),
    };
    let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1) as f32;
    let size = (h * 0.85 / (lines.len() as f32 * 1.2)).min((w - 8.0) / (longest * 0.52)).clamp(2.0, 14.0);
    let mut content = format!("q 0.13 0.36 0.72 RG 0.75 w 0.5 0.5 {:.2} {:.2} re S Q\nBT /F1 {size:.2} Tf 0.1 0.1 0.12 rg {:.2} TL\n", w - 1.0, h - 1.0, size * 1.2)
        .into_bytes();
    let top = (h + lines.len() as f32 * size * 1.2) / 2.0 - size;
    content.extend_from_slice(format!("4 {top:.2} Td\n").as_bytes());
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            content.extend_from_slice(b"T*\n");
        }
        let mut s = Vec::new();
        incremental::write_object(&mut s, &Object::String(win_ansi(line), StringFormat::Literal));
        content.extend_from_slice(&s);
        content.extend_from_slice(b" Tj\n");
    }
    content.extend_from_slice(b"ET");

    let theta = (rotation as f32).to_radians();
    let (sin, cos) = (theta.sin().round(), theta.cos().round());
    let mut fonts = Dictionary::new();
    fonts.set("F1", Object::Reference(font));
    let mut resources = Dictionary::new();
    resources.set("Font", Object::Dictionary(fonts));
    let mut dict = Dictionary::new();
    dict.set("Type", Object::Name(b"XObject".to_vec()));
    dict.set("Subtype", Object::Name(b"Form".to_vec()));
    dict.set("BBox", Object::Array(vec![0.into(), 0.into(), Object::Real(w), Object::Real(h)]));
    dict.set("Matrix", Object::Array([cos, sin, -sin, cos, 0.0, 0.0].map(Object::Real).to_vec()));
    dict.set("Resources", Object::Dictionary(resources));
    Object::Stream(lopdf::Stream::new(dict, content))
}

/// `s` in WinAnsi encoding; characters it lacks become '?'.
/// Whether every character of `s` has a WinAnsi code.
fn in_win_ansi(s: &str) -> bool {
    s.chars().zip(win_ansi(s)).all(|(c, b)| b != b'?' || c == '?')
}

fn win_ansi(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match c as u32 {
            0x20..=0x7e | 0xa0..=0xff => c as u8,
            0x2019 => 0x92,
            0x2018 => 0x91,
            0x201c => 0x93,
            0x201d => 0x94,
            0x2013 => 0x96,
            0x2014 => 0x97,
            0x20ac => 0x80,
            _ => b'?',
        })
        .collect()
}

// ---- Checking ----------------------------------------------------------------

/// Checks every signature in the file `pdf`.
pub fn verify_pdf(pdf: &[u8]) -> Vec<SignatureInfo> {
    let Ok(doc) = Document::load_mem(pdf) else { return Vec::new() };
    let pages: BTreeMap<ObjectId, u32> = doc.get_pages().into_iter().map(|(n, id)| (id, n - 1)).collect();
    let mut found = Vec::new();
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).ok();
    let acro = root
        .and_then(|r| doc.get_dictionary(r).ok())
        .and_then(|c| c.get(b"AcroForm").ok())
        .and_then(|a| resolve(&doc, a).as_dict().ok().cloned());
    let fields = acro
        .as_ref()
        .and_then(|a| a.get(b"Fields").ok())
        .map(|f| resolve(&doc, f).as_array().cloned().unwrap_or_default())
        .unwrap_or_default();
    let mut stack: Vec<(Object, String, Option<Vec<u8>>)> =
        fields.into_iter().rev().map(|f| (f, String::new(), None)).collect();
    let mut seen = std::collections::HashSet::new();
    while let Some((field, parent, inherited_ft)) = stack.pop() {
        if let Object::Reference(r) = field
            && !seen.insert(r)
        {
            continue;
        }
        let Ok(dict) = resolve(&doc, &field).as_dict() else { continue };
        let part = dict.get(b"T").ok().and_then(|t| t.as_str().ok()).map(decode_text).unwrap_or_default();
        let name = match (parent.is_empty(), part.is_empty()) {
            (true, _) => part,
            (false, true) => parent.clone(),
            (false, false) => format!("{parent}.{part}"),
        };
        let ft = dict.get(b"FT").ok().and_then(|f| f.as_name().ok()).map(<[u8]>::to_vec).or(inherited_ft);
        if let Ok(Object::Array(kids)) = dict.get(b"Kids").map(|k| resolve(&doc, k)) {
            stack.extend(kids.iter().rev().map(|k| (k.clone(), name.clone(), ft.clone())));
        }
        if ft.as_deref() != Some(b"Sig") {
            continue;
        }
        let Some(value) = dict.get(b"V").ok().and_then(|v| resolve(&doc, v).as_dict().ok()) else { continue };
        let widget = match &field {
            Object::Reference(r) => Some(*r),
            _ => None,
        };
        let page = dict
            .get(b"P")
            .ok()
            .and_then(|p| p.as_reference().ok())
            .and_then(|p| pages.get(&p).copied())
            .or_else(|| widget.and_then(|w| page_of(&doc, &pages, w)));
        found.push(check(pdf, name, page, value));
    }
    found
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    match o {
        Object::Reference(r) => doc.get_object(*r).unwrap_or(o),
        _ => o,
    }
}

fn page_of(doc: &Document, pages: &BTreeMap<ObjectId, u32>, widget: ObjectId) -> Option<u32> {
    pages.iter().find_map(|(&id, &n)| {
        let annots = doc.get_dictionary(id).ok()?.get(b"Annots").ok()?;
        resolve(doc, annots)
            .as_array()
            .ok()?
            .iter()
            .any(|a| a.as_reference().ok() == Some(widget))
            .then_some(n)
    })
}

fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xfe, 0xff]) {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        bytes.iter().map(|&b| b as char).collect()
    }
}

fn check(pdf: &[u8], field: String, page: Option<u32>, sig: &Dictionary) -> SignatureInfo {
    let text = |key: &[u8]| {
        sig.get(key).ok().and_then(|v| v.as_str().ok()).map(decode_text).filter(|s| !s.is_empty())
    };
    let mut info = SignatureInfo {
        field,
        page,
        status: SignatureStatus::Unknown,
        problem: None,
        signer: text(b"Name"),
        issuer: None,
        self_signed: false,
        time: text(b"M").and_then(|m| crate::document::parse_pdf_date(&m)),
        reason: text(b"Reason"),
        location: text(b"Location"),
        contact: text(b"ContactInfo"),
        format: sig
            .get(b"SubFilter")
            .ok()
            .and_then(|f| f.as_name().ok())
            .map(|n| String::from_utf8_lossy(n).into_owned())
            .unwrap_or_default(),
        changed_after: false,
        certificate_expired: false,
    };
    if let Err(problem) = check_into(pdf, sig, &mut info) {
        info.problem = Some(problem.0);
        info.status = if problem.1 { SignatureStatus::Invalid } else { SignatureStatus::Unknown };
    } else {
        info.status = SignatureStatus::Valid;
    }
    info
}

/// A reason a check failed; `true` when the signature is invalid rather than
/// uncheckable.
struct Problem(String, bool);

fn unknown(msg: &str) -> Problem {
    Problem(msg.into(), false)
}

fn invalid(msg: &str) -> Problem {
    Problem(msg.into(), true)
}

fn check_into(pdf: &[u8], sig: &Dictionary, info: &mut SignatureInfo) -> std::result::Result<(), Problem> {
    if !matches!(info.format.as_str(), "ETSI.CAdES.detached" | "adbe.pkcs7.detached") {
        return Err(unknown(&format!("signatures of type {} cannot be checked", info.format)));
    }
    let range: Vec<usize> = sig
        .get(b"ByteRange")
        .and_then(Object::as_array)
        .map_err(|_| unknown("the signature has no byte range"))?
        .iter()
        .map(|o| o.as_i64().ok().and_then(|v| usize::try_from(v).ok()))
        .collect::<Option<_>>()
        .ok_or_else(|| unknown("the byte range is malformed"))?;
    let [a, b, c, d] = range[..] else { return Err(unknown("the byte range is malformed")) };
    let fits = a == 0 && b <= c && c.checked_add(d).is_some_and(|e| e <= pdf.len()) && c > 0;
    if !fits || pdf.get(b) != Some(&b'<') || pdf.get(c - 1) != Some(&b'>') {
        return Err(invalid("the signed byte range does not match the file"));
    }
    info.changed_after = c + d < trimmed_len(pdf);
    let contents =
        hex_decode(&pdf[b + 1..c - 1]).ok_or_else(|| invalid("the signature value is malformed"))?;

    let mut reader =
        der::SliceReader::new(&contents).map_err(|_| unknown("the signature value is unreadable"))?;
    let content = <ContentInfo as der::Decode>::decode(&mut reader)
        .map_err(|_| unknown("the signature value is unreadable"))?;
    if content.content_type != ID_SIGNED_DATA {
        return Err(unknown("the signature value is not a CMS signature"));
    }
    let data: SignedData =
        content.content.decode_as().map_err(|_| unknown("the signature value is unreadable"))?;
    let signer = data.signer_infos.0.iter().next().ok_or_else(|| unknown("the signature has no signer"))?;
    let certs: Vec<&Certificate> = data
        .certificates
        .as_ref()
        .map(|s| {
            s.0.iter()
                .filter_map(|c| match c {
                    CertificateChoices::Certificate(c) => Some(c),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let cert = certs
        .iter()
        .find(|c| match &signer.sid {
            SignerIdentifier::IssuerAndSerialNumber(i) => {
                c.tbs_certificate().issuer() == &i.issuer
                    && c.tbs_certificate().serial_number() == &i.serial_number
            }
            SignerIdentifier::SubjectKeyIdentifier(ski) => {
                c.tbs_certificate().extensions().into_iter().flatten().any(|e| {
                    e.extn_id == Oid::new_unwrap("2.5.29.14")
                        && e.extn_value.as_bytes().ends_with(ski.0.as_bytes())
                })
            }
        })
        .ok_or_else(|| unknown("the signer's certificate is not in the signature"))?;
    let tbs = cert.tbs_certificate();
    info.signer = Some(display_name(tbs.subject()));
    info.issuer = Some(display_name(tbs.issuer()));
    info.self_signed = tbs.subject() == tbs.issuer();

    // The time: the signature dictionary's, or the signed signing-time.
    let attrs = signer.signed_attrs.as_ref();
    let attr =
        |oid: Oid| attrs.and_then(|a| a.iter().find(|x| x.oid == oid)).and_then(|x| x.values.iter().next());
    if info.time.is_none()
        && let Some(t) = attr(ID_SIGNING_TIME).and_then(|v| v.decode_as::<x509_cert::time::Time>().ok())
    {
        info.time = Some(iso(t.to_unix_duration().as_secs() as i64));
    }
    if let Some(t) = info.time.as_deref().and_then(iso_secs) {
        let v = tbs.validity();
        let (from, to) = (
            v.not_before.to_unix_duration().as_secs() as i64,
            v.not_after.to_unix_duration().as_secs() as i64,
        );
        info.certificate_expired = t < from || t > to;
    }

    // The file's bytes, against the signed digest.
    let digest_oid = signer.digest_alg.oid;
    let digest = hash(digest_oid, &[&pdf[a..a + b], &pdf[c..c + d]])
        .ok_or_else(|| unknown("the signature uses an unsupported digest algorithm"))?;
    let message = match attrs {
        Some(attrs) => {
            let signed: OctetString = attr(ID_MESSAGE_DIGEST)
                .and_then(|v| v.decode_as().ok())
                .ok_or_else(|| invalid("the signature has no message digest"))?;
            if signed.as_bytes() != digest.as_slice() {
                return Err(invalid("the document was changed after it was signed"));
            }
            attrs.to_der().map_err(|_| unknown("the signed attributes are unreadable"))?
        }
        None => Vec::new(),
    };
    let signature = signer.signature.as_bytes();
    let spki = tbs.subject_public_key_info();
    let key_bytes = spki.subject_public_key.raw_bytes();
    let sig_oid = signer.signature_algorithm.oid;
    let hash_oid = match sig_oid {
        RSA_SHA1 => SHA1,
        RSA_SHA256 | ECDSA_SHA256 => SHA256,
        RSA_SHA384 | ECDSA_SHA384 => SHA384,
        RSA_SHA512 | ECDSA_SHA512 => SHA512,
        _ => digest_oid,
    };
    let prehash = match attrs {
        Some(_) => hash(hash_oid, &[&message]).ok_or_else(|| unknown("unsupported digest algorithm"))?,
        None => digest,
    };
    let ok = match spki.algorithm.oid {
        RSA => {
            use rsa::pkcs1::DecodeRsaPublicKey;
            let key = rsa::PublicKey::from_pkcs1_der(key_bytes)
                .map_err(|_| unknown("the certificate's key is unreadable"))?;
            match hash_oid {
                SHA1 => key.pkcs1v15_verify_prehash::<sha1::Sha1>(&prehash, signature).is_ok(),
                SHA256 => key.pkcs1v15_verify_prehash::<sha2::Sha256>(&prehash, signature).is_ok(),
                SHA384 => key.pkcs1v15_verify_prehash::<sha2::Sha384>(&prehash, signature).is_ok(),
                SHA512 => key.pkcs1v15_verify_prehash::<sha2::Sha512>(&prehash, signature).is_ok(),
                _ => return Err(unknown("the signature uses an unsupported algorithm")),
            }
        }
        EC_PUBLIC_KEY => {
            use signature::hazmat::PrehashVerifier;
            let curve = spki.algorithm.parameters.as_ref().and_then(|p| p.decode_as::<Oid>().ok());
            match curve {
                Some(P256) => {
                    let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(key_bytes)
                        .map_err(|_| unknown("the certificate's key is unreadable"))?;
                    let s = p256::ecdsa::Signature::from_der(signature)
                        .map_err(|_| invalid("the signature value is malformed"))?;
                    key.verify_prehash(&prehash, &s).is_ok()
                }
                Some(P384) => {
                    let key = p384::ecdsa::VerifyingKey::from_sec1_bytes(key_bytes)
                        .map_err(|_| unknown("the certificate's key is unreadable"))?;
                    let s = p384::ecdsa::Signature::from_der(signature)
                        .map_err(|_| invalid("the signature value is malformed"))?;
                    key.verify_prehash(&prehash, &s).is_ok()
                }
                _ => return Err(unknown("the certificate uses an unsupported curve")),
            }
        }
        _ => return Err(unknown("the certificate uses an unsupported key type")),
    };
    if !ok {
        return Err(invalid("the signature does not match the signer's certificate"));
    }
    Ok(())
}

/// The file's length without trailing whitespace, which some tools add.
fn trimmed_len(pdf: &[u8]) -> usize {
    pdf.len() - pdf.iter().rev().take_while(|b| b.is_ascii_whitespace() || **b == 0).count()
}

fn hex_decode(hex: &[u8]) -> Option<Vec<u8>> {
    let digits: Vec<u8> = hex.iter().copied().filter(|b| !b.is_ascii_whitespace()).collect();
    let val = |b: u8| (b as char).to_digit(16).map(|v| v as u8);
    digits.chunks(2).map(|p| Some(val(p[0])? << 4 | val(*p.get(1).unwrap_or(&b'0'))?)).collect()
}

fn hash(oid: Oid, parts: &[&[u8]]) -> Option<Vec<u8>> {
    fn run<D: Digest>(parts: &[&[u8]]) -> Vec<u8> {
        let mut d = D::new();
        for p in parts {
            d.update(p);
        }
        d.finalize().to_vec()
    }
    Some(match oid {
        SHA1 => run::<sha1::Sha1>(parts),
        SHA256 => run::<sha2::Sha256>(parts),
        SHA384 => run::<sha2::Sha384>(parts),
        SHA512 => run::<sha2::Sha512>(parts),
        _ => return None,
    })
}

fn attribute(oid: Oid, value: Any) -> Result<Attribute> {
    Ok(Attribute { oid, values: SetOfVec::try_from(vec![value]).map_err(der_err)? })
}

fn octets(bytes: &[u8]) -> Result<OctetString> {
    OctetString::new(bytes.to_vec()).map_err(der_err)
}

fn der_err(e: der::Error) -> Error {
    Error::InvalidRequest(format!("could not encode the signature: {e}"))
}

fn build_err(e: impl std::fmt::Display) -> Error {
    Error::InvalidRequest(format!("could not create the certificate: {e}"))
}

/// A name's common name, or the whole name when it has none.
fn display_name(name: &x509_cert::name::Name) -> String {
    name.common_name().ok().flatten().map(|cn| cn.value().into_owned()).unwrap_or_else(|| name.to_string())
}

fn email_of(name: &x509_cert::name::Name) -> Option<String> {
    let email = Oid::new_unwrap("1.2.840.113549.1.9.1");
    name.iter()
        .find(|a| a.oid == email)
        .and_then(|a| a.value.decode_as::<der::asn1::Ia5String>().ok())
        .map(|s| s.to_string())
}

/// Escapes a value for an RFC 4514 distinguished name.
fn rfc4514(value: &str) -> String {
    let mut out = String::new();
    for (i, c) in value.chars().enumerate() {
        if matches!(c, ',' | '+' | '"' | '\\' | '<' | '>' | ';' | '=') || (i == 0 && matches!(c, '#' | ' ')) {
            out.push('\\');
        }
        out.push(c);
    }
    if out.ends_with(' ') {
        out.insert(out.len() - 1, '\\');
    }
    out
}

fn iso(secs: i64) -> String {
    let d = crate::ffi::pdf_date_at(secs);
    crate::document::parse_pdf_date(&d).unwrap_or(d)
}

/// Seconds since 1970 for an ISO 8601 time as `parse_pdf_date` writes it.
fn iso_secs(iso: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| iso.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, mi, s) = (n(11..13).unwrap_or(0), n(14..16).unwrap_or(0), n(17..19).unwrap_or(0));
    let offset = match iso.get(19..) {
        Some(z) if z.len() >= 6 && (z.starts_with('+') || z.starts_with('-')) => {
            let sign = if z.starts_with('-') { -1 } else { 1 };
            sign * (z[1..3].parse::<i64>().ok()? * 3600 + z[4..6].parse::<i64>().ok()? * 60)
        }
        _ => 0,
    };
    // Days from civil (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + s - offset)
}
