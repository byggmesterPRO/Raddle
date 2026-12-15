use super::{
    Cause, Uses,
    class_set::ClassSet,
    dependents::{Classes, Set},
    visitor::Access,
};

pub(crate) fn transitive<'a>(
    (analysis, uses): (&ClassSet<'a>, Option<&Uses<'a>>),
    processing: Option<Cause<'a>>,
    changed: &Set<'a>,
    constant: Option<&'a str>,
) -> Result<Classes<'a>, Cause<'a>> {
    let mut found = Classes::default();
    if changed.is_empty() {
        return Ok(found);
    }
    if let Some(cause) = processing {
        return Err(cause);
    }
    if let Some(class) = constant.filter(|_| uses.is_none()) {
        return Err(Cause::Constant(class));
    }
    let mut visited = Set::default();
    let mut remaining = Vec::new();
    remaining.extend(changed.iter().copied());
    while let Some(current) = remaining.pop() {
        if !visited.insert(current) {
            continue;
        }
        found.accessible.insert(current);
        let mut visit = |access, dependent| match access {
            Access::Private => {
                found.private.insert(dependent);
            }
            Access::Accessible => remaining.push(dependent),
        };
        analysis.dependents(current, &mut visit)?;
        if let Some(uses) = uses {
            uses.users(current, visit);
        }
    }
    changed.iter().for_each(|class| {
        found.private.remove(class);
        found.accessible.remove(class);
    });
    Ok(found)
}

pub(crate) fn changed_constant<'a>(analysis: &ClassSet<'a>, classes: &Set<'a>) -> Option<&'a str> {
    classes
        .iter()
        .copied()
        .find(|class| !analysis.constants(class).is_empty())
}

pub(crate) fn classpath<'a>(
    current: &ClassSet<'a>,
    previous: &ClassSet<'a>,
    output: (&ClassSet<'a>, Option<&Uses<'a>>),
    processing: Option<Cause<'a>>,
) -> Result<Classes<'a>, Cause<'a>> {
    let mut changed = current.changed_since(previous)?;
    let affected = transitive((previous, None), None, &changed, None)?;
    changed.extend(affected.into_all());
    let constant = changed.iter().copied().find(|class| {
        let constants = current.constants(class);
        previous
            .constants(class)
            .iter()
            .any(|constant| !constants.contains(constant))
    });
    transitive(output, processing, &changed, constant)
}
