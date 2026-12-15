import com.sun.source.tree.ClassTree;
import com.sun.source.tree.CompilationUnitTree;
import com.sun.source.tree.IdentifierTree;
import com.sun.source.tree.ImportTree;
import com.sun.source.tree.MemberSelectTree;
import com.sun.source.tree.MethodInvocationTree;
import com.sun.source.tree.ModuleTree;
import com.sun.source.tree.Tree;
import com.sun.source.tree.VariableTree;
import com.sun.source.util.JavacTask;
import com.sun.source.util.Plugin;
import com.sun.source.util.TaskEvent;
import com.sun.source.util.TaskListener;
import com.sun.source.util.TreePath;
import com.sun.source.util.TreePathScanner;
import com.sun.source.util.Trees;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import javax.lang.model.element.Element;
import javax.lang.model.element.Modifier;
import javax.lang.model.element.TypeElement;
import javax.lang.model.element.VariableElement;
import javax.lang.model.util.Elements;
import javax.lang.model.util.Types;

/**
 * Records which classes use the constants of which others, as gradle's ConstantsCollector does: javac copies a
 * constant's value into its users, so their class files do not name the class it came from. Each use is a line
 * "origin +user" when the user's own constants are computed from it, else "origin -user". Unlike gradle's, it
 * takes every constant field for one others can read, whatever its modifiers, and the type a constant is read
 * through for an origin beside the one that declares it: missing either leaves a class with an old value.
 */
public final class ConstantsPlugin implements Plugin {
    @Override
    public String getName() {
        return "RaddleConstants";
    }

    /** Starts without -Xplugin. */
    @Override
    public boolean autoStart() {
        return true;
    }

    @Override
    public void init(JavacTask task, String... arguments) {
        if (CompilerServer.CONSTANTS.get() != null) {
            return; // a compile started by the one being recorded
        }
        Set<String> uses = new LinkedHashSet<>();
        CompilerServer.CONSTANTS.set(uses);
        task.addTaskListener(new TaskListener() {
            @Override
            public void finished(TaskEvent event) {
                if (event.getKind() != TaskEvent.Kind.ANALYZE || CompilerServer.CONSTANTS.get() != uses) {
                    return;
                }
                try {
                    new Visitor(Trees.instance(task), task.getElements(), task.getTypes(), uses)
                            .scan(new TreePath(event.getCompilationUnit()), null);
                } catch (RuntimeException | StackOverflowError unreadable) {
                    CompilerServer.CONSTANTS.remove(); // unrecorded, rather than a compile that fails
                }
            }
        });
    }

    /** Visits with the class being visited, behind the sign its uses of constants get. */
    private static final class Visitor extends TreePathScanner<Void, String> {
        private static final String PACKAGE_INFO = "package-info";
        private final Trees trees;
        private final Elements elements;
        private final Types types;
        private final Set<String> uses;
        private final List<TypeElement> imported = new ArrayList<>();

        Visitor(Trees trees, Elements elements, Types types, Set<String> uses) {
            this.trees = trees;
            this.elements = elements;
            this.types = types;
            this.uses = uses;
        }

        @Override
        public Void visitCompilationUnit(CompilationUnitTree unit, String user) {
            if (!unit.getSourceFile().getName().endsWith(PACKAGE_INFO + ".java")) {
                return super.visitCompilationUnit(unit, user);
            }
            Tree name = unit.getPackageName();
            return super.visitCompilationUnit(unit, "+" + (name == null ? "" : slashed(name) + "/") + PACKAGE_INFO);
        }

        @Override
        public Void visitImport(ImportTree tree, String user) {
            if (tree.isStatic()) {
                TreePath member = new TreePath(getCurrentPath(), tree.getQualifiedIdentifier());
                Element type = qualifier(member, (MemberSelectTree) tree.getQualifiedIdentifier());
                if (type instanceof TypeElement) {
                    imported.add((TypeElement) type);
                }
            }
            return null;
        }

        @Override
        public Void visitModule(ModuleTree module, String user) {
            return super.visitModule(module, "+module-info");
        }

        @Override
        public Void visitClass(ClassTree type, String user) {
            Element element = trees.getElement(getCurrentPath());
            return super.visitClass(type, element instanceof TypeElement ? "-" + binary((TypeElement) element) : user);
        }

        @Override
        public Void visitVariable(VariableTree variable, String user) {
            Set<Modifier> modifiers = variable.getModifiers().getFlags();
            boolean accessible = modifiers.contains(Modifier.STATIC)
                    && modifiers.contains(Modifier.FINAL)
                    && !modifiers.contains(Modifier.PRIVATE)
                    && variable.getInitializer() != null
                    && !(variable.getInitializer() instanceof MethodInvocationTree);
            boolean read = user != null && (accessible || isConstant(trees.getElement(getCurrentPath())));
            return super.visitVariable(variable, read ? "+" + user.substring(1) : user);
        }

        @Override
        public Void visitMemberSelect(MemberSelectTree select, String user) {
            Element constant = trees.getElement(getCurrentPath());
            if (user != null && isConstant(constant)) {
                use(constant.getEnclosingElement(), user);
                use(qualifier(getCurrentPath(), select), user);
            }
            return super.visitMemberSelect(select, user);
        }

        @Override
        public Void visitIdentifier(IdentifierTree identifier, String user) {
            Element constant = trees.getElement(getCurrentPath());
            if (user != null && isConstant(constant)) {
                Element owner = constant.getEnclosingElement();
                use(owner, user);
                for (TypeElement type : imported) {
                    if (types.isSubtype(types.erasure(type.asType()), types.erasure(owner.asType()))) {
                        use(type, user);
                    }
                }
            }
            return super.visitIdentifier(identifier, user);
        }

        private Element qualifier(TreePath path, MemberSelectTree select) {
            return trees.getElement(new TreePath(path, select.getExpression()));
        }

        private static boolean isConstant(Element element) {
            return element instanceof VariableElement
                    && element.getEnclosingElement() instanceof TypeElement
                    && ((VariableElement) element).getConstantValue() != null;
        }

        private void use(Element origin, String user) {
            if (origin instanceof TypeElement && !binary((TypeElement) origin).equals(user.substring(1))) {
                uses.add(binary((TypeElement) origin) + " " + user);
            }
        }

        private String binary(TypeElement type) {
            return slashed(elements.getBinaryName(type));
        }

        private static String slashed(Object name) {
            return name.toString().replace('.', '/');
        }
    }
}
