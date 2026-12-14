use std::slice;

use raddle_model::{
    ArtifactSelection, ComponentRequest, PlatformCategory, ProjectId, RuleTarget, Substitute, composite_providers,
};
use smallvec::SmallVec;

use super::{
    config::{CATEGORY_ATTRIBUTE, ENFORCED_PLATFORM, JAR_EXTENSION, REGULAR_PLATFORM},
    descriptor::{
        Artifact, Attribute, AttributeValue, Dependency, SelectionCause, Target, declared_attribute, selectors,
    },
    entities::Rule,
    state::{Converted, ResolveState},
    version::Requested,
};

impl<'a> ResolveState<'a> {
    pub fn substitute(&mut self, dependency: &'a Dependency<'a>) -> Substituted<'a> {
        let strategy = self.build.strategies().strategy(self.root);
        let requested = dependency.target;
        let (forced, request, version) = match requested {
            Target::Module { module, version } => (
                strategy.forced(module.group, module.name).map(|forced| Target::Module {
                    module,
                    version: Requested::Required(forced.parts().0),
                }),
                ComponentRequest::Module {
                    group: module.group,
                    name: module.name,
                },
                Some(version),
            ),
            Target::Project(project) => (None, ComponentRequest::Project(project), None),
        };
        let plain = dependency.attributes.is_empty() && dependency.capabilities.is_empty();
        let substituted = strategy.substitute(request, |constraint| {
            plain && version.is_some_and(|version| version.matches(constraint))
        });
        let (target, force) = match substituted {
            Some((_, substitution, same_module)) => {
                (Some(target(&substitution.target)), forced.is_some() || same_module)
            }
            None => (forced, forced.is_some()),
        };
        let mut reasons = SmallVec::<[Reason<'a>; 2]>::new();
        if let Some((_, substitution, _)) = substituted {
            reasons.push((SelectionCause::SelectedByRule, substitution.because.as_deref()));
        }
        let ruled = self.ruled(requested, target, &mut reasons);
        let target = ruled.map_or(target, |(ruled, _)| Some(ruled));
        let composite = match self.composite(requested, target.unwrap_or(requested)) {
            Ok(composite) => composite,
            Err(failure) => return (dependency, false, Rule::Failed(failure)),
        };
        if composite.is_some() {
            reasons.push((SelectionCause::CompositeBuild, None));
        }
        let Some(target) = composite.map(Target::Project).or(target) else {
            return (dependency, false, Rule::Unruled);
        };
        let (attributes, capabilities, artifacts) = match substituted {
            None => (dependency.attributes, dependency.capabilities, dependency.artifacts),
            Some((_, substitution, _)) if matches!(substitution.target, Substitute::Project(_)) => {
                (dependency.attributes, dependency.capabilities, dependency.artifacts)
            }
            Some((index, substitution, _)) => {
                let (attributes, capabilities) = self.converted(index, &substitution.target);
                let artifacts = match &substitution.artifacts {
                    ArtifactSelection::Kept => dependency.artifacts,
                    ArtifactSelection::Jar(classifier) => slice::from_ref(self.arena.alloc(Artifact {
                        name: None,
                        kind: None,
                        classifier: classifier.as_deref(),
                        extension: Some(JAR_EXTENSION),
                    })),
                    ArtifactSelection::Without => &[],
                };
                (attributes, capabilities, artifacts)
            }
        };
        let (attributes, capabilities) = match ruled {
            Some((_, true)) => (&[][..], &[][..]),
            Some((_, false)) | None => (attributes, capabilities),
        };
        let substituted = self.arena.alloc(Dependency {
            target,
            artifacts,
            attributes,
            capabilities,
            ..*dependency
        });
        let rule = if reasons.is_empty() {
            Rule::Unruled
        } else {
            Rule::Selected(self.arena.alloc_slice_copy(&reasons))
        };
        (substituted, force, rule)
    }

    fn ruled(
        &self,
        requested: Target<'a>,
        target: Option<Target<'a>>,
        reasons: &mut SmallVec<[Reason<'a>; 2]>,
    ) -> Option<Ruled<'a>> {
        let Target::Module { module, .. } = requested else {
            return None;
        };
        let strategy = self.build.strategies().strategy(self.root);
        strategy
            .each_dependency(module.group, module.name)
            .fold(None, |ruled, rule| {
                let Some(chosen) = &rule.target else {
                    return ruled;
                };
                let current = ruled.map_or(target, |(current, _)| Some(current));
                let next = match chosen {
                    RuleTarget::Version(version) => Target::Module {
                        module: match current {
                            Some(Target::Module { module, .. }) => module,
                            Some(Target::Project(_)) | None => module,
                        },
                        version: Requested::Declared(version),
                    },
                    RuleTarget::Module(module, version) => Target::Module {
                        module: module.into(),
                        version: Requested::Declared(version),
                    },
                };
                reasons.push((SelectionCause::SelectedByRule, rule.because.as_deref()));
                let cleared = matches!(chosen, RuleTarget::Module(..)) || matches!(current, Some(Target::Project(_)));
                Some((next, cleared))
            })
    }

    fn composite(&mut self, requested: Target<'a>, target: Target<'a>) -> Result<Option<ProjectId>, usize> {
        let Target::Module { module, .. } = target else {
            return Ok(None);
        };
        let (projects, publications) = (self.build.projects(), self.build.publications());
        let offers = |project| {
            let offered = publications.implicit(project);
            (offered.group, offered.artifact) == (module.group, module.name)
        };
        let providers = composite_providers(self.build.included_builds(), |id| projects.children(id), offers)
            .collect::<SmallVec<[ProjectId; 2]>>();
        match providers[..] {
            [] => Ok(None),
            [project] => Ok(Some(project)),
            _ => Err(self.not_unique(requested, target, &providers)),
        }
    }
}

type Ruled<'a> = (Target<'a>, bool);

type Reason<'a> = (SelectionCause, Option<&'a str>);

pub type Substituted<'a> = (&'a Dependency<'a>, bool, Rule<'a>);

const REGULAR: &[Attribute<'static>] = &[(CATEGORY_ATTRIBUTE, AttributeValue::Text(REGULAR_PLATFORM))];
const ENFORCED: &[Attribute<'static>] = &[(CATEGORY_ATTRIBUTE, AttributeValue::Text(ENFORCED_PLATFORM))];

impl<'a> ResolveState<'a> {
    fn converted(&mut self, index: usize, target: &'a Substitute) -> Converted<'a> {
        if let Some(Some(converted)) = self.substitutions.get(index) {
            return *converted;
        }
        let converted = match target {
            Substitute::Module {
                category: Some(PlatformCategory::Regular),
                capabilities,
                ..
            } => (REGULAR, selectors(self.arena, capabilities)),
            Substitute::Module {
                category: Some(PlatformCategory::Enforced),
                capabilities,
                ..
            } => (ENFORCED, selectors(self.arena, capabilities)),
            Substitute::Module {
                attributes,
                capabilities,
                category: None,
                ..
            } => (
                &*self
                    .arena
                    .alloc_slice_fill_iter(attributes.iter().map(declared_attribute)),
                selectors(self.arena, capabilities),
            ),
            Substitute::Project(_) => (&[][..], &[][..]),
        };
        if self.substitutions.len() <= index {
            self.substitutions.resize(index + 1, None);
        }
        self.substitutions[index] = Some(converted);
        converted
    }
}

fn target(selector: &Substitute) -> Target<'_> {
    match selector {
        Substitute::Module { module, version, .. } => Target::Module {
            module: module.into(),
            version: Requested::Declared(version),
        },
        Substitute::Project(project) => Target::Project(*project),
    }
}
