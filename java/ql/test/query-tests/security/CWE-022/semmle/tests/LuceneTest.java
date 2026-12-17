import java.io.IOException;
import java.nio.file.Path;
import java.nio.file.Paths;

import javax.servlet.http.HttpServletRequest;

import org.apache.lucene.store.FSDirectory;
import org.apache.lucene.store.LockFactory;
import org.apache.lucene.store.MMapDirectory;
import org.apache.lucene.store.NIOFSDirectory;

public class LuceneTest {
    private Path source(HttpServletRequest request) {
        return Paths.get(request.getParameter("dir")); // $ Source[java/path-injection]
    }

    // BAD: the user chooses which directory Lucene creates and opens
    public void tainted(HttpServletRequest request, LockFactory lock) throws IOException {
        Path dir = source(request);
        FSDirectory.open(dir); // $ Alert[java/path-injection]
        FSDirectory.open(dir, lock); // $ Alert[java/path-injection]
        new MMapDirectory(dir); // $ Alert[java/path-injection]
        new MMapDirectory(dir, lock); // $ Alert[java/path-injection]
        new MMapDirectory(dir, 1 << 20); // $ Alert[java/path-injection]
        new MMapDirectory(dir, lock, 1 << 20); // $ Alert[java/path-injection]
        new NIOFSDirectory(dir); // $ Alert[java/path-injection]
        new NIOFSDirectory(dir, lock); // $ Alert[java/path-injection]
    }

    // GOOD: constant paths
    public void constant(LockFactory lock) throws IOException {
        Path dir = Paths.get("/var/lib/index");
        FSDirectory.open(dir);
        FSDirectory.open(dir, lock);
        new MMapDirectory(dir);
        new MMapDirectory(dir, lock, 1 << 20);
        new NIOFSDirectory(dir);
        new NIOFSDirectory(dir, lock);
    }

    // GOOD: only the lock factory / chunk size are user-influenced, not the path
    public void tainted_non_path_args(HttpServletRequest request, LockFactory lock) throws IOException {
        int chunk = Integer.parseInt(request.getParameter("chunk"));
        new MMapDirectory(Paths.get("/var/lib/index"), chunk);
        new MMapDirectory(Paths.get("/var/lib/index"), lock, chunk);
    }
}
