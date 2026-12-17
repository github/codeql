using System.IO;
using System.IO.Compression;
using Semmle.Extraction.CSharp;
using Semmle.Util;
using Xunit;

namespace Semmle.Extraction.Tests
{
    public class TrapWriterTests
    {
        [Theory]
        [InlineData("")]
        [InlineData("#1=\"test\"\nfiles(#1, \"test.cs\", \"caf\u00e9\")\n")]
        public void ZstdCompressionRoundTrip(string contents)
        {
            var logger = new LoggerStub();
            using var directory = new TemporaryDirectory(Directory.CreateTempSubdirectory().FullName, "TRAP test", logger);
            var path = new PathTransformer(new PathCacheStub(), null).Transform("test.cs");
            string trapFile;

            using (var writer = new TrapWriter(logger, path, directory.ToString(), null, TrapWriter.CompressionMode.Zstd, discardDuplicates: false))
            {
                writer.Writer.Write(contents);
                trapFile = writer.TrapFile;
            }

            Assert.EndsWith(".trap.zst", trapFile);
            Assert.Single(Directory.GetFiles(directory.ToString(), "*", SearchOption.AllDirectories));
            using var file = File.OpenRead(trapFile);
            using var decompressor = new ZstandardStream(file, System.IO.Compression.CompressionMode.Decompress);
            using var reader = new StreamReader(decompressor);
            Assert.Equal(contents, reader.ReadToEnd());
        }
    }
}
