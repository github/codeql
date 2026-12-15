import com.intellij.lang.LighterASTNode;
import com.intellij.lang.PsiBuilderFactory;
import com.intellij.openapi.util.Disposer;
import com.intellij.openapi.util.Ref;
import com.intellij.util.diff.FlyweightCapableTreeStructure;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Locale;
import org.jetbrains.kotlin.cli.CompilerConfigurationCreationKt;
import org.jetbrains.kotlin.cli.jvm.compiler.EnvironmentConfigFiles;
import org.jetbrains.kotlin.cli.jvm.compiler.KotlinCoreEnvironment;
import org.jetbrains.kotlin.config.CompilerConfiguration;
import org.jetbrains.kotlin.lexer.KotlinLexer;
import org.jetbrains.kotlin.parsing.KotlinLightParser;
import org.jetbrains.kotlin.parsing.KotlinParserDefinition;

/** Test-only driver for JetBrains' compiler LightTree; never loaded by the extractor. */
public final class Oracle {
    private static int[] byteOffsets(String text) {
        int[] offsets = new int[text.length() + 1];
        for (int i = 0, bytes = 0; i < text.length();) {
            int cp = text.codePointAt(i);
            if (Character.charCount(cp) == 2) offsets[i + 1] = -1;
            i += Character.charCount(cp);
            bytes += cp <= 0x7f ? 1 : cp <= 0x7ff ? 2 : cp <= 0xffff ? 3 : 4;
            offsets[i] = bytes;
        }
        return offsets;
    }

    private static long visit(FlyweightCapableTreeStructure<LighterASTNode> tree,
                              LighterASTNode node, int[] offsets, StringBuilder out) {
        Ref<LighterASTNode[]> ref = new Ref<>();
        int n = tree.getChildren(node, ref);
        if (out != null) {
            int start = offsets[node.getStartOffset()], end = offsets[node.getEndOffset()];
            if (start < 0 || end < 0) throw new IllegalStateException("Split surrogate pair");
            out.append(node.getTokenType()).append('\t').append(start).append('\t')
               .append(end).append('\t').append(n).append('\n');
        }
        long count = 1;
        if (n > 0) {
            var children = ref.get();
            for (int i = 0; i < n; i++) count += visit(tree, children[i], offsets, out);
            tree.disposeChildren(children, n);
        }
        return count;
    }

    private record Source(String text, boolean script) {}

    public static void main(String[] args) throws Exception {
        var disposable = Disposer.newDisposable();
        try {
            var configuration = CompilerConfigurationCreationKt.create(CompilerConfiguration.Companion);
            KotlinCoreEnvironment.createForProduction(disposable, configuration, EnvironmentConfigFiles.JVM_CONFIG_FILES);
            var factory = PsiBuilderFactory.getInstance();
            var definition = new KotlinParserDefinition();
            boolean bench = args.length != 0 && args[0].equals("--bench");
            var paths = bench ? new String(System.in.readAllBytes(), StandardCharsets.UTF_8).split("\0") : args;
            var files = new ArrayList<Source>();
            long bytes = 0;
            for (var name : paths) {
                var path = Path.of(name);
                files.add(new Source(Files.readString(path), name.endsWith(".kts")));
                bytes += Files.size(path);
            }
            long[] times = new long[7];
            long nodes = 0;
            for (int run = -1; run < (bench ? times.length : 0); run++) {
                long start = System.nanoTime();
                nodes = 0;
                for (var file : files) {
                    var builder = factory.createBuilder(definition, new KotlinLexer(), file.text());
                    var tree = KotlinLightParser.INSTANCE.parse(builder, file.script());
                    var out = bench ? null : new StringBuilder();
                    nodes += visit(tree, tree.getRoot(), bench ? null : byteOffsets(file.text()), out);
                    if (!bench) System.out.print(out.append('\n'));
                }
                if (run >= 0) times[run] = System.nanoTime() - start;
            }
            if (bench) {
                Arrays.sort(times);
                double seconds = times[3] / 1e9;
                System.out.printf(Locale.ROOT, "%d files, %d bytes, %d nodes; median %.3f s (%.1f MiB/s)%n",
                        files.size(), bytes, nodes, seconds, bytes / 1048576.0 / seconds);
            }
        } finally {
            Disposer.dispose(disposable);
        }
    }
}
