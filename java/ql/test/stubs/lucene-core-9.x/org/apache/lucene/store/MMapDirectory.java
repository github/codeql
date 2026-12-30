package org.apache.lucene.store;

import java.io.IOException;
import java.nio.file.Path;

public class MMapDirectory extends FSDirectory {
  public MMapDirectory(Path path) throws IOException {
    super(path, null);
  }

  public MMapDirectory(Path path, LockFactory lockFactory) throws IOException {
    super(path, lockFactory);
  }

  public MMapDirectory(Path path, int maxChunkSize) throws IOException {
    super(path, null);
  }

  public MMapDirectory(Path path, LockFactory lockFactory, int maxChunkSize) throws IOException {
    super(path, lockFactory);
  }
}
