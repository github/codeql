package org.apache.lucene.store;

import java.io.IOException;
import java.nio.file.Path;

public class NIOFSDirectory extends FSDirectory {
  public NIOFSDirectory(Path path) throws IOException {
    super(path, null);
  }

  public NIOFSDirectory(Path path, LockFactory lockFactory) throws IOException {
    super(path, lockFactory);
  }
}
