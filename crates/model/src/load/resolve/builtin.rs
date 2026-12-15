use std::{
    borrow::Cow,
    collections::{BTreeMap, btree_map::Entry},
};

use raddle_option::builtins;

use super::{Draft, LoadError, LoadErrorKind, Slot};

pub fn declare(declared: &mut BTreeMap<Cow<'static, str>, Slot>, build_root: bool) -> Result<(), LoadError> {
    builtins(build_root).try_for_each(|builtin| match declared.entry(Cow::Borrowed(builtin.name())) {
        Entry::Occupied(_) => Err(LoadErrorKind::DuplicateTask(Cow::Borrowed(builtin.name())).into()),
        Entry::Vacant(slot) => {
            slot.insert((Draft::Builtin(builtin), None));
            Ok(())
        }
    })
}
