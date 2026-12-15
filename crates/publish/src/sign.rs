use std::{
    fmt::{self, Display},
    fs::File,
    io::{BufReader, Cursor, Write},
    path::Path,
};

use pgp::{
    composed::{ArmorOptions, Deserializable, DetachedSignature, SignedSecretKey},
    crypto::hash::HashAlgorithm,
    types::{KeyDetails, Password, SigningKey},
};
use raddle_model::{Build, Publish, Scope};

use super::{
    PublishError,
    config::{
        IN_MEMORY_KEY, IN_MEMORY_KEY_ID, IN_MEMORY_PASSWORD, KEY_ID_PREFIX, KEY_RING, SHORT_KEY_ID, SIGNATURE_EXTENSION,
    },
    error::Failure,
    repository, write,
};

enum Selected {
    Primary,
    Subkey(usize),
}

pub fn sign(build: &Build, dir: &Path, publish: &Publish, task: impl Display) -> Result<(), PublishError> {
    let publication = build.publications().get(publish.publication);
    let property = |name: &str| build.properties().get(Scope::Project(publication.project()), name);
    let Some((key, selected, password)) = signatory(dir, property)? else {
        return match publication.signing() {
            Some(false) => Ok(()),
            _ => Err(PublishError::Signatory(task.to_string())),
        };
    };
    let password = Password::from(password);
    repository::published(build, publish, publication)?
        .iter()
        .try_for_each(|artifact| {
            let read = |source| Failure::Read {
                path: artifact.file.as_path().to_path_buf(),
                source,
            };
            let data = BufReader::new(File::open(&artifact.file).map_err(read)?);
            let signature = match selected {
                Selected::Primary => detached(&key.primary_key, &password, data),
                Selected::Subkey(index) => detached(&key.secret_subkeys[index].key, &password, data),
            };
            let armored = signature
                .and_then(|signature| signature.to_armored_string(ArmorOptions::default()))
                .map_err(|error| PublishError::Key(error.to_string()))?;
            let path = artifact.file.with_added_extension(SIGNATURE_EXTENSION);
            Ok(write(&path, |out| out.write_all(armored.as_bytes()))?)
        })
}

fn detached(
    key: &impl SigningKey,
    password: &Password,
    data: BufReader<File>,
) -> pgp::errors::Result<DetachedSignature> {
    DetachedSignature::sign_binary_data(rand::thread_rng(), key, password, HashAlgorithm::Sha512, data)
}

fn signatory<'p>(
    dir: &Path,
    property: impl Fn(&str) -> Option<&'p str>,
) -> Result<Option<(SignedSecretKey, Selected, &'p str)>, PublishError> {
    let invalid = |message: String| PublishError::Key(message);
    if let Some(armored) = property(IN_MEMORY_KEY) {
        let password = property(IN_MEMORY_PASSWORD).unwrap_or_default();
        let (key, _) = SignedSecretKey::from_armor_single(Cursor::new(armored))
            .map_err(|_| invalid("Could not read PGP secret key".to_owned()))?;
        let Some(id) = property(IN_MEMORY_KEY_ID) else {
            return Ok(Some((key, Selected::Primary, password)));
        };
        let wanted = normalized(id)?;
        let selected =
            selected(&key, wanted).ok_or_else(|| invalid(format!("Cannot find key with id '{id}' in key data")))?;
        return Ok(Some((key, selected, password)));
    }
    let [Some(id), Some(ring), Some(password)] = KEY_RING.map(&property) else {
        return Ok(None);
    };
    let wanted = normalized(id)?;
    let file = dir.join(ring);
    let opened = File::open(&file).map_err(|_| {
        invalid(format!(
            "Unable to retrieve secret key from key ring file '{}' as it does not exist",
            file.display()
        ))
    })?;
    let source = format!("file: {}", file.display());
    let unreadable = || {
        invalid(format!(
            "Unable to read secret key from {source} (it may not be a PGP secret key ring)"
        ))
    };
    let keys = SignedSecretKey::from_bytes_many(BufReader::new(opened)).map_err(|_| unreadable())?;
    keys.filter_map(Result::ok)
        .find_map(|key| selected(&key, wanted).map(|selected| (key, selected)))
        .map(|(key, selected)| Some((key, selected, password)))
        .ok_or_else(|| {
            let wanted = fmt::from_fn(|f| wanted.iter().try_for_each(|byte| write!(f, "{byte:02X}")));
            invalid(format!(
                "did not find secret key for id '{wanted}' in key source '{source}'"
            ))
        })
}

fn selected(key: &SignedSecretKey, wanted: [u8; SHORT_KEY_ID / 2]) -> Option<Selected> {
    let matches = |id: &[u8]| id.ends_with(&wanted);
    if matches(key.primary_key.legacy_key_id().as_ref()) {
        return Some(Selected::Primary);
    }
    key.secret_subkeys
        .iter()
        .position(|subkey| matches(subkey.key.legacy_key_id().as_ref()))
        .map(Selected::Subkey)
}

fn normalized(id: &str) -> Result<[u8; SHORT_KEY_ID / 2], PublishError> {
    let upper = id.to_ascii_uppercase();
    let hex = match upper.len() {
        10 if upper.starts_with(KEY_ID_PREFIX) => &upper[KEY_ID_PREFIX.len()..],
        10 => {
            return Err(PublishError::Key(format!(
                "10 character key IDs must start with 0x (given value: {id})"
            )));
        }
        SHORT_KEY_ID if id.starts_with(KEY_ID_PREFIX) => {
            return Err(PublishError::Key(format!(
                "8 character key IDs must not start with 0x (given value: {id})"
            )));
        }
        SHORT_KEY_ID => &upper,
        _ => {
            return Err(PublishError::Key(format!(
                "The key ID must be in a valid form (eg 00B5050F or 0x00B5050F), given value: {id}"
            )));
        }
    };
    let invalid = || PublishError::Key(format!("the key id '{id}' is not a valid hex string"));
    let mut bytes = [0; SHORT_KEY_ID / 2];
    bytes.iter_mut().enumerate().try_for_each(|(index, byte)| {
        let pair = hex.get(index * 2..index * 2 + 2).ok_or_else(invalid)?;
        *byte = u8::from_str_radix(pair, 16).map_err(|_| invalid())?;
        Ok::<_, PublishError>(())
    })?;
    Ok(bytes)
}
