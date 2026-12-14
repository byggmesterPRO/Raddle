use std::iter;

use itertools::{Either, Itertools};

use super::{
    ConfigurationId, Configurations, FileSource, ProjectId, Projects, Publications, TaskId, TaskSpec,
    composite_providers, dependency::Declared,
};

pub type Composite<'a> = (&'a Projects, &'a Publications, &'a [ProjectId]);

pub fn wired<'a>(
    spec: &'a TaskSpec,
    configurations: &'a Configurations,
    composite: Composite<'a>,
) -> impl Iterator<Item = TaskId> + 'a {
    spec.inputs()
        .chain(spec.sources())
        .flat_map(move |source| match source {
            FileSource::Pattern(_) => Either::Left(None.into_iter()),
            FileSource::Outputs(task) => Either::Left(Some(*task).into_iter()),
            FileSource::Configuration(configuration) => {
                Either::Right(build_dependencies(configurations, *configuration, composite).into_iter())
            }
        })
}

fn build_dependencies(
    configurations: &Configurations,
    id: ConfigurationId,
    (projects, publications, included): Composite<'_>,
) -> Vec<TaskId> {
    let mut seen = Vec::new();
    let mut pending = vec![id];
    let mut tasks = Vec::new();
    while let Some(next) = pending.pop() {
        if seen.contains(&next) {
            continue;
        }
        seen.push(next);
        configurations.dependencies(next).for_each(|dependency| {
            let (project, target) = match dependency {
                Declared::Project(project, target, _) => (project, target),
                Declared::Module { module, .. } => {
                    let offers = |project| {
                        let offered = publications.implicit(project);
                        (offered.group, offered.artifact) == (module.group(), module.name())
                    };
                    let providers = composite_providers(included, |id| projects.children(id), offers);
                    let Ok(project) = providers.exactly_one() else {
                        return;
                    };
                    (project, None)
                }
                Declared::ProjectConstraint(..) | Declared::Files(_) | Declared::Constraint { .. } => return,
            };
            let targets = target.map_or_else(
                || Either::Right(configurations.variants(project)),
                |target| Either::Left(iter::once(target)),
            );
            targets.for_each(|target| {
                tasks.extend(configurations.artifacts(target));
                if configurations.get(target).is_transitive() {
                    pending.push(target);
                }
            });
        });
    }
    tasks
}
