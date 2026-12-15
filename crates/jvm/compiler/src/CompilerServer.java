import java.io.BufferedOutputStream;
import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import javax.tools.JavaCompiler;
import javax.tools.ToolProvider;

public final class CompilerServer {
    private static final int MAGIC = 0x52616464;

    public static void main(String[] arguments) throws IOException {
        JavaCompiler compiler = ToolProvider.getSystemJavaCompiler();
        if (compiler == null) {
            return;
        }
        new URL("jar:file:server.jar!/").openConnection().setDefaultUseCaches(false);
        BufferedReader requests = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        DataOutputStream replies = new DataOutputStream(new BufferedOutputStream(System.out));
        ByteArrayOutputStream output = new ByteArrayOutputStream();
        PrintStream captured = new PrintStream(output, true, "UTF-8");
        System.setOut(captured);
        System.setErr(captured);
        for (String file = requests.readLine(); file != null && !file.isEmpty(); file = requests.readLine()) {
            output.reset();
            int code = compiler.run(null, captured, captured, "@" + file);
            captured.flush();
            byte[] bytes = output.toByteArray();
            replies.writeInt(MAGIC);
            replies.writeInt(code);
            replies.writeInt(bytes.length);
            replies.write(bytes);
            replies.flush();
        }
        System.exit(0);
    }
}
