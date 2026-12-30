package org.apache.lucene.store;

import java.io.IOException;
import java.nio.file.Path;

public abstract class FSDirectory extends Directory {
  protected FSDirectory(Path path, LockFactory lockFactory) throws IOException {}

  public static FSDirectory open(Path path) throws IOException {
    return null;
  }

  public static FSDirectory open(Path path, LockFactory lockFactory) throws IOException {
    return null;
  }

  public void close() throws IOException {}
}
