use std::fs;
use std::path::Path;

use modshell_abi::ABI_VERSION;
use modshell_manifest::ModuleManifest;
use rustbridge_bundle::BundleLoader;
use rustbridge_bundle::builder::verify_sha256;
use rustbridge_consumer::SignatureCheck;

/// Name of the module's manifest among the bundle's schema files.
const MANIFEST_NAME: &str = "module.json";
/// Largest `module.json`, in bytes. Every manifest is read when the shell starts.
const MAX_MANIFEST_SIZE: u64 = 1024 * 1024;

/// Which bundles may be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Trust {
    /// All of them. Signatures are not looked at, so anyone who can write to the modules directory
    /// can run code in the shell.
    Anyone,
    /// Only bundles signed with the secret key that belongs to this public key, in base64.
    Key(String),
}

impl Trust {
    /// Trusts the key in a minisign public key file, such as `rustbridge keygen` writes.
    ///
    /// Returns `None` if there is no key in it.
    #[must_use]
    pub fn from_key_file(contents: &str) -> Option<Self> {
        let mut lines = contents.lines().map(str::trim);
        let key = lines.find(|line| !line.is_empty() && !line.starts_with("untrusted comment:"))?;
        Some(Self::Key(key.to_owned()))
    }

    pub(crate) fn check(&self) -> SignatureCheck<'_> {
        match self {
            Self::Anyone => SignatureCheck::Skip,
            Self::Key(key) => SignatureCheck::TrustedKey(key),
        }
    }
}

/// Reads the module's manifest. The library stays in the bundle: it is neither unpacked nor loaded.
///
/// The error says what is wrong, for the user.
pub(crate) fn read_manifest(path: &Path, trust: &Trust) -> Result<ModuleManifest, String> {
    // Opening something else, such as a named pipe, could wait forever.
    if !fs::metadata(path).is_ok_and(|metadata| metadata.is_file()) {
        return Err("it is not a readable file".to_owned());
    }
    let mut bundle = BundleLoader::open(path).map_err(|error| error.to_string())?;
    bundle.set_max_file_size(MAX_MANIFEST_SIZE);
    if *trust != Trust::Anyone && !bundle.has_signatures() {
        return Err("it is not signed".to_owned());
    }
    // The signature covers the bundle's own manifest, which has the checksum of the module's.
    bundle
        .verify_manifest_signature(trust.check())
        .map_err(|error| error.to_string())?;
    let Some(info) = bundle.manifest().schemas.get(MANIFEST_NAME) else {
        return Err(format!("it has no {MANIFEST_NAME}"));
    };
    let (path, checksum) = (info.path.clone(), info.checksum.clone());
    let json = bundle.read_file(&path).map_err(|error| error.to_string())?;
    // `read_file` does not check this.
    if !verify_sha256(&json, &checksum) {
        return Err(format!("the checksum of {MANIFEST_NAME} is wrong"));
    }
    let manifest = ModuleManifest::parse(&json).map_err(|error| error.to_string())?;
    if manifest.abi != ABI_VERSION {
        return Err(format!(
            "it was built for version {} of the module contract, but this shell has version {ABI_VERSION}",
            manifest.abi
        ));
    }
    if !bundle.supports_current_platform() {
        return Err("it was not built for this system".to_owned());
    }
    Ok(manifest)
}
