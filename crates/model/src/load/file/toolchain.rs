use super::{JavaTool, Spec, TaskFile, TaskProperty};

pub struct Tools {
    compiler: Option<Spec>,
    javadoc: Option<Spec>,
    launcher: Option<Spec>,
}

impl TaskFile {
    pub(super) const fn tools(&mut self) -> Tools {
        Tools {
            compiler: self.java_compiler.take(),
            javadoc: self.javadoc_tool.take(),
            launcher: self.java_launcher.take(),
        }
    }
}

impl Tools {
    pub fn given(&self) -> impl Iterator<Item = TaskProperty> {
        [
            (TaskProperty::JavaCompiler, self.compiler.is_some()),
            (TaskProperty::JavadocTool, self.javadoc.is_some()),
            (TaskProperty::JavaLauncher, self.launcher.is_some()),
        ]
        .into_iter()
        .filter_map(|(property, given)| given.then_some(property))
    }

    pub fn into_spec(self, tool: JavaTool) -> Option<Spec> {
        match tool {
            JavaTool::Javac => self.compiler,
            JavaTool::Javadoc => self.javadoc,
            JavaTool::Java => self.launcher,
        }
    }
}
