pub(crate) type Member = (u8, &'static str, &'static str, &'static str);

pub(crate) const MAGIC: u32 = 0xCAFE_BABE;
pub(crate) const UTF8: u8 = 1;
pub(crate) const INTEGER: u8 = 3;
pub(crate) const FLOAT: u8 = 4;
pub(crate) const LONG: u8 = 5;
pub(crate) const DOUBLE: u8 = 6;
pub(crate) const CLASS: u8 = 7;
pub(crate) const STRING: u8 = 8;
pub(crate) const FIELD_REF: u8 = 9;
pub(crate) const METHOD_REF: u8 = 10;
pub(crate) const INTERFACE_METHOD_REF: u8 = 11;
pub(crate) const NAME_AND_TYPE: u8 = 12;
pub(crate) const METHOD_HANDLE: u8 = 15;
pub(crate) const METHOD_TYPE: u8 = 16;
pub(crate) const DYNAMIC: u8 = 17;
pub(crate) const INVOKE_DYNAMIC: u8 = 18;
pub(crate) const MODULE: u8 = 19;
pub(crate) const PACKAGE: u8 = 20;
pub(crate) const INVOKE_STATIC: u8 = 6;
pub(crate) const PRIVATE: u16 = 0x0002;
pub(crate) const CONSTANT: u16 = 0x0008 | 0x0010;
pub(crate) const SIGNATURE: &str = "Signature";
pub(crate) const CONSTANT_VALUE: &str = "ConstantValue";
pub(crate) const CODE: &str = "Code";
pub(crate) const LOCAL_VARIABLE_TABLE: &str = "LocalVariableTable";
pub(crate) const LOCAL_VARIABLE_TYPE_TABLE: &str = "LocalVariableTypeTable";
pub(crate) const ANNOTATIONS: &str = "RuntimeVisibleAnnotations";
pub(crate) const INVISIBLE_ANNOTATIONS: &str = "RuntimeInvisibleAnnotations";
pub(crate) const PARAMETER_ANNOTATIONS: &str = "RuntimeVisibleParameterAnnotations";
pub(crate) const INVISIBLE_PARAMETER_ANNOTATIONS: &str = "RuntimeInvisibleParameterAnnotations";
pub(crate) const TYPE_ANNOTATIONS: &str = "RuntimeVisibleTypeAnnotations";
pub(crate) const INVISIBLE_TYPE_ANNOTATIONS: &str = "RuntimeInvisibleTypeAnnotations";
pub(crate) const MODULE_ATTRIBUTE: &str = "Module";
pub(crate) const BOOTSTRAP_METHODS: &str = "BootstrapMethods";
pub(crate) const ANNOTATION_INTERFACE: &str = "java/lang/annotation/Annotation";
pub(crate) const RETENTION: &str = "Ljava/lang/annotation/Retention;";
pub(crate) const RETENTION_POLICY: &str = "Ljava/lang/annotation/RetentionPolicy;";
pub(crate) const SOURCE_RETENTION: &str = "SOURCE";
pub(crate) const CONSTANT_BOOTSTRAPS_INVOKE: Member = (
    METHOD_REF,
    "java/lang/invoke/ConstantBootstraps",
    "invoke",
    "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/Class;Ljava/lang/invoke/MethodHandle;[Ljava/lang/Object;)Ljava/lang/Object;",
);
pub(crate) const CLASS_DESC_OF: Member = (
    INTERFACE_METHOD_REF,
    "java/lang/constant/ClassDesc",
    "of",
    "(Ljava/lang/String;)Ljava/lang/constant/ClassDesc;",
);
pub(crate) const PLATFORM_PREFIX: &str = "java/";
pub(crate) const MODULE_INFO: &str = "module-info";
pub(crate) const PACKAGE_INFO: &str = "package-info";
pub(crate) const PACKAGE_SEPARATOR: char = '/';
pub(crate) const BINARY_SEPARATOR: char = '.';
pub(crate) const INNER_CLASS_SEPARATOR: char = '$';
pub(crate) const HEADER_SEPARATOR: char = '_';
pub(crate) const JAVA_EXTENSION: &str = ".java";
pub(crate) const CLASS_EXTENSION: &str = ".class";
pub(crate) const HEADER_EXTENSION: &str = ".h";
pub(crate) const JAR_EXTENSION: &str = "jar";
