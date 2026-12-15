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
pub(crate) const VERSION_SIZE: usize = 4;
pub(crate) const INDEX_SIZE: usize = 2;
pub(crate) const ENUM_SIZE: usize = 4;
pub(crate) const CODE_HEADER_SIZE: usize = 4;
pub(crate) const HANDLER_SIZE: usize = 8;
pub(crate) const LOCAL_VARIABLE_PREFIX: usize = 6;
pub(crate) const LOCAL_VARIABLE_SUFFIX: usize = 2;
pub(crate) const LOCAL_VARIABLE_TARGETS: [u8; 2] = [0x40, 0x41];
pub(crate) const LOCAL_VARIABLE_SIZE: usize = 6;
pub(crate) const PATH_ENTRY_SIZE: usize = 2;
pub(crate) const TARGET_SIZES: [(u8, u8, usize); 7] = [
    (0x00, 0x01, 1),
    (0x10, 0x12, 2),
    (0x13, 0x15, 0),
    (0x16, 0x16, 1),
    (0x17, 0x17, 2),
    (0x42, 0x46, 2),
    (0x47, 0x4B, 3),
];
pub(crate) const ENUM_TAG: u8 = b'e';
pub(crate) const CLASS_TAG: u8 = b'c';
pub(crate) const ANNOTATION_TAG: u8 = b'@';
pub(crate) const ARRAY_TAG: u8 = b'[';
pub(crate) const CONTINUATION_MASK: u8 = 0x3F;
pub(crate) const TWO_BYTE_MASK: u8 = 0x1F;
pub(crate) const THREE_BYTE_MASK: u8 = 0x0F;
pub(crate) const CONTINUATION_BITS: u32 = 6;
/// What parts the class a constant is from and the signed class that uses it.
pub(crate) const USE_SEPARATOR: char = ' ';
/// The sign of a user whose own constants are computed from the constant it uses.
pub(crate) const ACCESSIBLE_USE: &str = "+";
pub(crate) const CLASS_SIZE_LIMIT: u64 = 1 << 26;
pub(crate) const SIGNATURE: &str = "Signature";
pub(crate) const SOURCE_FILE: &str = "SourceFile";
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
