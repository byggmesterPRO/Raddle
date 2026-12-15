import java.io.BufferedOutputStream;
import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.io.PrintStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.FileSystems;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.nio.file.StandardCopyOption;
import java.nio.file.attribute.PosixFilePermissions;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.Set;
import java.util.concurrent.atomic.AtomicInteger;
import javax.tools.JavaCompiler;
import javax.tools.ToolProvider;

/**
 * Compiles for every build that connects with its token, each compile on its own thread, until idle. Arguments:
 * the idle milliseconds, the registry file, and "attached" to exit when standard input ends; or "prime", an output
 * directory and a source file to compile once, so the classes javac loads can be recorded.
 */
public final class CompilerServer {
    /** The uses of constants this thread's compile recorded, or null when no ConstantsPlugin ran in it. */
    static final ThreadLocal<Set<String>> CONSTANTS = new ThreadLocal<Set<String>>();
    private static final int GREETING = 0x52616464;
    private static final int TOKEN_BYTES = 16;
    private static final int UNRECORDED = -1;
    private static final int HANDSHAKE_MILLIS = 5000;
    private static final String UNAVAILABLE = "unavailable";
    private static final String FAILED = "failed";
    private static final InheritableThreadLocal<ByteArrayOutputStream> CAPTURE =
            new InheritableThreadLocal<ByteArrayOutputStream>();
    private static final AtomicInteger ACTIVE = new AtomicInteger();

    public static void main(String[] arguments) throws IOException {
        JavaCompiler compiler = ToolProvider.getSystemJavaCompiler();
        if ("prime".equals(arguments[0])) {
            System.exit(compiler.run(null, null, null, "-d", arguments[1], arguments[2]));
        }
        Path registry = Paths.get(arguments[1]);
        if (compiler == null) {
            registered(registry, UNAVAILABLE);
            return;
        }
        try {
            serve(compiler, Integer.parseInt(arguments[0]), registry, arguments.length > 2);
        } catch (Throwable failure) {
            registered(registry, FAILED);
            System.exit(1);
        }
    }

    private static void serve(JavaCompiler compiler, int idle, Path registry, boolean attached) throws IOException {
        new URL("jar:file:server.jar!/").openConnection().setDefaultUseCaches(false);
        byte[] random = new byte[TOKEN_BYTES];
        new SecureRandom().nextBytes(random);
        StringBuilder hex = new StringBuilder();
        for (byte value : random) {
            hex.append(String.format("%02x", value));
        }
        byte[] token = (hex + "\n").getBytes(StandardCharsets.US_ASCII);
        ServerSocket server = new ServerSocket(0, 64, InetAddress.getByName("127.0.0.1"));
        server.setSoTimeout(idle);
        PrintStream routed = new PrintStream(new Routed(), true, "UTF-8");
        System.setOut(routed);
        System.setErr(routed);
        if (attached) {
            Thread watcher = new Thread(CompilerServer::exitWithInput);
            watcher.setDaemon(true);
            watcher.start();
        }
        String line = server.getLocalPort() + " " + hex;
        registered(registry, line);
        while (true) {
            try {
                Socket client = server.accept();
                new Thread(() -> answer(compiler, client, token)).start();
            } catch (SocketTimeoutException timedOut) {
                if (ACTIVE.get() == 0) {
                    retired(registry, line, server);
                }
            }
        }
    }

    private static void exitWithInput() {
        try {
            while (System.in.read() >= 0) {
                // the build this server belongs to is still running
            }
        } catch (IOException ended) {
            // the build has gone
        }
        System.exit(0);
    }

    /** Unregisters, if no newer server took the registry, and stops before another build can connect. */
    private static void retired(Path registry, String line, ServerSocket server) throws IOException {
        if (Files.exists(registry)
                && new String(Files.readAllBytes(registry), StandardCharsets.UTF_8).trim().equals(line)) {
            Files.deleteIfExists(registry);
        }
        server.close();
        System.exit(0);
    }

    /** Tells the builds where this server listens, replacing whole what an earlier server wrote. */
    private static void registered(Path registry, String line) throws IOException {
        Path written = registry.resolveSibling(registry.getFileName() + "." + System.nanoTime() + ".tmp");
        Files.write(written, (line + "\n").getBytes(StandardCharsets.UTF_8));
        if (FileSystems.getDefault().supportedFileAttributeViews().contains("posix")) {
            Files.setPosixFilePermissions(written, PosixFilePermissions.fromString("rw-------"));
        }
        Files.move(written, registry, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
    }

    private static void answer(JavaCompiler compiler, Socket socket, byte[] token) {
        try (Socket client = socket) {
            client.setSoTimeout(HANDSHAKE_MILLIS);
            DataInputStream input = new DataInputStream(client.getInputStream());
            byte[] offered = new byte[token.length];
            input.readFully(offered);
            if (!MessageDigest.isEqual(token, offered)) {
                return;
            }
            ACTIVE.incrementAndGet();
            try {
                DataOutputStream reply = new DataOutputStream(new BufferedOutputStream(client.getOutputStream()));
                reply.writeInt(GREETING);
                reply.flush();
                client.setSoTimeout(0);
                String file = new BufferedReader(new InputStreamReader(input, StandardCharsets.UTF_8)).readLine();
                compiled(compiler, file, reply);
            } finally {
                ACTIVE.decrementAndGet();
            }
        } catch (IOException ignored) {
            // the build that asked has gone; nothing is waiting for the reply
        }
    }

    private static void compiled(JavaCompiler compiler, String file, DataOutputStream reply) throws IOException {
        ByteArrayOutputStream output = new ByteArrayOutputStream();
        PrintStream captured = new PrintStream(output, true, "UTF-8");
        CAPTURE.set(output);
        int code;
        Set<String> constants;
        try {
            code = compiler.run(null, captured, captured, "@" + file);
            constants = CONSTANTS.get();
        } finally {
            CAPTURE.remove();
            CONSTANTS.remove();
        }
        captured.flush();
        byte[] bytes = output.toByteArray();
        byte[] uses = constants == null ? new byte[0] : String.join("\n", constants).getBytes(StandardCharsets.UTF_8);
        reply.writeInt(code);
        reply.writeInt(bytes.length);
        reply.writeInt(constants == null ? UNRECORDED : uses.length);
        reply.write(bytes);
        reply.write(uses);
        reply.flush();
    }

    /** Sends what a compile's processors print to System.out and System.err to that compile's output. */
    private static final class Routed extends OutputStream {
        public void write(int value) {
            ByteArrayOutputStream output = CAPTURE.get();
            if (output != null) {
                output.write(value);
            }
        }

        public void write(byte[] bytes, int offset, int length) {
            ByteArrayOutputStream output = CAPTURE.get();
            if (output != null) {
                output.write(bytes, offset, length);
            }
        }
    }
}
