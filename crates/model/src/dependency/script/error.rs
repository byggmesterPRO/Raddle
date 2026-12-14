use thiserror::Error;

use super::config::{
    CORE_NAMESPACE, DIFFERENT_ON_CLASSPATH, EXCLUSIVE_PLUGIN_REPOSITORIES, UNKNOWN_ON_CLASSPATH, UNRUNNABLE,
};

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("Plugin with id '{0}' not found.")]
    Unknown(String),
    #[error("plugin id '{0}' is invalid: {1}")]
    Id(String, String),
    #[error("plugin version '' is invalid: {0}")]
    Version(&'static str),
    #[error("Plugin with id '{0}' was already requested at line {1}")]
    Duplicate(String, usize),
    #[error("Cannot provide multiple default versions for the same plugin.")]
    DefaultVersion,
    #[error("Cannot apply a plugin from within a pluginManagement block.")]
    ManagementApply,
    #[error("Invalid format: '{0}'. {1}")]
    Module(String, &'static str),
    #[error("{EXCLUSIVE_PLUGIN_REPOSITORIES}")]
    Exclusive,
    #[error("Error resolving plugin {0}")]
    Resolving(String, #[source] InvalidRequest),
    #[error("{0}")]
    NotFound(String),
    #[error("An exception occurred applying plugin request {0}")]
    Apply(String, #[source] Unrunnable),
    #[error(
        "An exception occurred applying plugin request [id: '{0}']\n> Failed to apply plugin '{CORE_NAMESPACE}.{0}'.\n   > {1}"
    )]
    Incompatible(String, &'static str),
}

#[derive(Debug, Error)]
pub enum InvalidRequest {
    #[error("Plugin '{0}' is a core Gradle plugin, {1}")]
    Core(String, &'static str),
    #[error("{UNKNOWN_ON_CLASSPATH}")]
    Unknown,
    #[error("{DIFFERENT_ON_CLASSPATH} ({0}).")]
    Different(String),
}

#[derive(Debug, Error)]
#[error("{UNRUNNABLE} '{0}' cannot be applied.")]
pub struct Unrunnable(pub(super) String);
