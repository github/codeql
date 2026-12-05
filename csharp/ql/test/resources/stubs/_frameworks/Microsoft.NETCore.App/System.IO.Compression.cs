// This file contains auto-generated code.
// Generated from `System.IO.Compression, Version=11.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089`.
namespace System
{
    namespace IO
    {
        namespace Compression
        {
            public enum CompressionLevel
            {
                Optimal = 0,
                Fastest = 1,
                NoCompression = 2,
                SmallestSize = 3,
            }
            public enum CompressionMode
            {
                Decompress = 0,
                Compress = 1,
            }
            public sealed class DeflateDecoder : System.IDisposable
            {
                public DeflateDecoder() => throw null;
                public System.Buffers.OperationStatus Decompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesConsumed, out int bytesWritten) => throw null;
                public void Dispose() => throw null;
                public void Reset() => throw null;
                public static bool TryDecompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten) => throw null;
            }
            public sealed class DeflateEncoder : System.IDisposable
            {
                public System.Buffers.OperationStatus Compress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesConsumed, out int bytesWritten, bool isFinalBlock) => throw null;
                public DeflateEncoder() => throw null;
                public DeflateEncoder(int quality) => throw null;
                public DeflateEncoder(int quality, int windowLog2) => throw null;
                public DeflateEncoder(System.IO.Compression.ZLibCompressionOptions options) => throw null;
                public void Dispose() => throw null;
                public System.Buffers.OperationStatus Flush(System.Span<byte> destination, out int bytesWritten) => throw null;
                public static long GetMaxCompressedLength(long inputLength) => throw null;
                public void Reset() => throw null;
                public static bool TryCompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten) => throw null;
                public static bool TryCompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten, int quality) => throw null;
                public static bool TryCompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten, int quality, int windowLog2) => throw null;
            }
            public class DeflateStream : System.IO.Stream
            {
                public System.IO.Stream BaseStream { get => throw null; }
                public override System.IAsyncResult BeginRead(byte[] buffer, int offset, int count, System.AsyncCallback asyncCallback, object asyncState) => throw null;
                public override System.IAsyncResult BeginWrite(byte[] buffer, int offset, int count, System.AsyncCallback asyncCallback, object asyncState) => throw null;
                public override bool CanRead { get => throw null; }
                public override bool CanSeek { get => throw null; }
                public override bool CanWrite { get => throw null; }
                public override void CopyTo(System.IO.Stream destination, int bufferSize) => throw null;
                public override System.Threading.Tasks.Task CopyToAsync(System.IO.Stream destination, int bufferSize, System.Threading.CancellationToken cancellationToken) => throw null;
                public DeflateStream(System.IO.Stream stream, System.IO.Compression.CompressionLevel compressionLevel) => throw null;
                public DeflateStream(System.IO.Stream stream, System.IO.Compression.CompressionLevel compressionLevel, bool leaveOpen) => throw null;
                public DeflateStream(System.IO.Stream stream, System.IO.Compression.CompressionMode mode) => throw null;
                public DeflateStream(System.IO.Stream stream, System.IO.Compression.CompressionMode mode, bool leaveOpen) => throw null;
                public DeflateStream(System.IO.Stream stream, System.IO.Compression.ZLibCompressionOptions compressionOptions, bool leaveOpen = default(bool)) => throw null;
                protected override void Dispose(bool disposing) => throw null;
                public override System.Threading.Tasks.ValueTask DisposeAsync() => throw null;
                public override int EndRead(System.IAsyncResult asyncResult) => throw null;
                public override void EndWrite(System.IAsyncResult asyncResult) => throw null;
                public override void Flush() => throw null;
                public override System.Threading.Tasks.Task FlushAsync(System.Threading.CancellationToken cancellationToken) => throw null;
                public override long Length { get => throw null; }
                public override long Position { get => throw null; set { } }
                public override int Read(byte[] buffer, int offset, int count) => throw null;
                public override int Read(System.Span<byte> buffer) => throw null;
                public override System.Threading.Tasks.Task<int> ReadAsync(byte[] buffer, int offset, int count, System.Threading.CancellationToken cancellationToken) => throw null;
                public override System.Threading.Tasks.ValueTask<int> ReadAsync(System.Memory<byte> buffer, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public override int ReadByte() => throw null;
                public override long Seek(long offset, System.IO.SeekOrigin origin) => throw null;
                public override void SetLength(long value) => throw null;
                public override void Write(byte[] buffer, int offset, int count) => throw null;
                public override void Write(System.ReadOnlySpan<byte> buffer) => throw null;
                public override System.Threading.Tasks.Task WriteAsync(byte[] buffer, int offset, int count, System.Threading.CancellationToken cancellationToken) => throw null;
                public override System.Threading.Tasks.ValueTask WriteAsync(System.ReadOnlyMemory<byte> buffer, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public override void WriteByte(byte value) => throw null;
            }
            public sealed class GZipDecoder : System.IDisposable
            {
                public GZipDecoder() => throw null;
                public System.Buffers.OperationStatus Decompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesConsumed, out int bytesWritten) => throw null;
                public void Dispose() => throw null;
                public void Reset() => throw null;
                public static bool TryDecompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten) => throw null;
            }
            public sealed class GZipEncoder : System.IDisposable
            {
                public System.Buffers.OperationStatus Compress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesConsumed, out int bytesWritten, bool isFinalBlock) => throw null;
                public GZipEncoder() => throw null;
                public GZipEncoder(int quality) => throw null;
                public GZipEncoder(int quality, int windowLog2) => throw null;
                public GZipEncoder(System.IO.Compression.ZLibCompressionOptions options) => throw null;
                public void Dispose() => throw null;
                public System.Buffers.OperationStatus Flush(System.Span<byte> destination, out int bytesWritten) => throw null;
                public static long GetMaxCompressedLength(long inputLength) => throw null;
                public void Reset() => throw null;
                public static bool TryCompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten) => throw null;
                public static bool TryCompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten, int quality) => throw null;
                public static bool TryCompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten, int quality, int windowLog2) => throw null;
            }
            public class GZipStream : System.IO.Stream
            {
                public System.IO.Stream BaseStream { get => throw null; }
                public override System.IAsyncResult BeginRead(byte[] buffer, int offset, int count, System.AsyncCallback asyncCallback, object asyncState) => throw null;
                public override System.IAsyncResult BeginWrite(byte[] buffer, int offset, int count, System.AsyncCallback asyncCallback, object asyncState) => throw null;
                public override bool CanRead { get => throw null; }
                public override bool CanSeek { get => throw null; }
                public override bool CanWrite { get => throw null; }
                public override void CopyTo(System.IO.Stream destination, int bufferSize) => throw null;
                public override System.Threading.Tasks.Task CopyToAsync(System.IO.Stream destination, int bufferSize, System.Threading.CancellationToken cancellationToken) => throw null;
                public GZipStream(System.IO.Stream stream, System.IO.Compression.CompressionLevel compressionLevel) => throw null;
                public GZipStream(System.IO.Stream stream, System.IO.Compression.CompressionLevel compressionLevel, bool leaveOpen) => throw null;
                public GZipStream(System.IO.Stream stream, System.IO.Compression.CompressionMode mode) => throw null;
                public GZipStream(System.IO.Stream stream, System.IO.Compression.CompressionMode mode, bool leaveOpen) => throw null;
                public GZipStream(System.IO.Stream stream, System.IO.Compression.ZLibCompressionOptions compressionOptions, bool leaveOpen = default(bool)) => throw null;
                protected override void Dispose(bool disposing) => throw null;
                public override System.Threading.Tasks.ValueTask DisposeAsync() => throw null;
                public override int EndRead(System.IAsyncResult asyncResult) => throw null;
                public override void EndWrite(System.IAsyncResult asyncResult) => throw null;
                public override void Flush() => throw null;
                public override System.Threading.Tasks.Task FlushAsync(System.Threading.CancellationToken cancellationToken) => throw null;
                public override long Length { get => throw null; }
                public override long Position { get => throw null; set { } }
                public override int Read(byte[] buffer, int offset, int count) => throw null;
                public override int Read(System.Span<byte> buffer) => throw null;
                public override System.Threading.Tasks.Task<int> ReadAsync(byte[] buffer, int offset, int count, System.Threading.CancellationToken cancellationToken) => throw null;
                public override System.Threading.Tasks.ValueTask<int> ReadAsync(System.Memory<byte> buffer, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public override int ReadByte() => throw null;
                public override long Seek(long offset, System.IO.SeekOrigin origin) => throw null;
                public override void SetLength(long value) => throw null;
                public override void Write(byte[] buffer, int offset, int count) => throw null;
                public override void Write(System.ReadOnlySpan<byte> buffer) => throw null;
                public override System.Threading.Tasks.Task WriteAsync(byte[] buffer, int offset, int count, System.Threading.CancellationToken cancellationToken) => throw null;
                public override System.Threading.Tasks.ValueTask WriteAsync(System.ReadOnlyMemory<byte> buffer, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public override void WriteByte(byte value) => throw null;
            }
            public class ZipArchive : System.IAsyncDisposable, System.IDisposable
            {
                public string Comment { get => throw null; set { } }
                public static System.Threading.Tasks.Task<System.IO.Compression.ZipArchive> CreateAsync(System.IO.Stream stream, System.IO.Compression.ZipArchiveMode mode, bool leaveOpen, System.Text.Encoding entryNameEncoding, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public System.IO.Compression.ZipArchiveEntry CreateEntry(string entryName) => throw null;
                public System.IO.Compression.ZipArchiveEntry CreateEntry(string entryName, System.IO.Compression.CompressionLevel compressionLevel) => throw null;
                public System.IO.Compression.ZipArchiveEntry CreateEntry(string entryName, System.IO.Compression.CompressionLevel compressionLevel, System.ReadOnlySpan<char> password, System.IO.Compression.ZipEncryptionMethod encryptionMethod) => throw null;
                public System.IO.Compression.ZipArchiveEntry CreateEntry(string entryName, System.ReadOnlySpan<char> password, System.IO.Compression.ZipEncryptionMethod encryptionMethod) => throw null;
                public ZipArchive(System.IO.Stream stream) => throw null;
                public ZipArchive(System.IO.Stream stream, System.IO.Compression.ZipArchiveMode mode) => throw null;
                public ZipArchive(System.IO.Stream stream, System.IO.Compression.ZipArchiveMode mode, bool leaveOpen) => throw null;
                public ZipArchive(System.IO.Stream stream, System.IO.Compression.ZipArchiveMode mode, bool leaveOpen, System.Text.Encoding entryNameEncoding) => throw null;
                public void Dispose() => throw null;
                protected virtual void Dispose(bool disposing) => throw null;
                public System.Threading.Tasks.ValueTask DisposeAsync() => throw null;
                protected virtual System.Threading.Tasks.ValueTask DisposeAsyncCore() => throw null;
                public System.Collections.ObjectModel.ReadOnlyCollection<System.IO.Compression.ZipArchiveEntry> Entries { get => throw null; }
                public System.IO.Compression.ZipArchiveEntry GetEntry(string entryName) => throw null;
                public System.IO.Compression.ZipArchiveMode Mode { get => throw null; }
            }
            public class ZipArchiveEntry
            {
                public System.IO.Compression.ZipArchive Archive { get => throw null; }
                public string Comment { get => throw null; set { } }
                public long CompressedLength { get => throw null; }
                public System.IO.Compression.ZipCompressionMethod CompressionMethod { get => throw null; }
                public uint Crc32 { get => throw null; }
                public void Delete() => throw null;
                public System.IO.Compression.ZipEncryptionMethod EncryptionMethod { get => throw null; }
                public int ExternalAttributes { get => throw null; set { } }
                public string FullName { get => throw null; }
                public bool IsEncrypted { get => throw null; }
                public System.DateTimeOffset LastWriteTime { get => throw null; set { } }
                public long Length { get => throw null; }
                public string Name { get => throw null; }
                public System.IO.Stream Open() => throw null;
                public System.IO.Stream Open(System.IO.FileAccess access) => throw null;
                public System.IO.Stream Open(System.IO.FileAccess access, System.ReadOnlySpan<char> password) => throw null;
                public System.IO.Stream Open(System.ReadOnlySpan<char> password) => throw null;
                public System.Threading.Tasks.Task<System.IO.Stream> OpenAsync(System.IO.FileAccess access, System.ReadOnlySpan<char> password, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public System.Threading.Tasks.Task<System.IO.Stream> OpenAsync(System.IO.FileAccess access, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public System.Threading.Tasks.Task<System.IO.Stream> OpenAsync(System.ReadOnlySpan<char> password, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public System.Threading.Tasks.Task<System.IO.Stream> OpenAsync(System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public override string ToString() => throw null;
                public ushort VersionMadeBy { get => throw null; }
            }
            public enum ZipArchiveMode
            {
                Read = 0,
                Create = 1,
                Update = 2,
            }
            public enum ZipCompressionMethod
            {
                Stored = 0,
                Deflate = 8,
                Deflate64 = 9,
            }
            public enum ZipEncryptionMethod
            {
                Unknown = -1,
                None = 0,
                ZipCrypto = 1,
                Aes128 = 2,
                Aes192 = 3,
                Aes256 = 4,
            }
            public sealed class ZLibCompressionOptions
            {
                public int CompressionLevel { get => throw null; set { } }
                public System.IO.Compression.ZLibCompressionStrategy CompressionStrategy { get => throw null; set { } }
                public ZLibCompressionOptions() => throw null;
                public static int DefaultWindowLog2 { get => throw null; }
                public static int MaxWindowLog2 { get => throw null; }
                public static int MinWindowLog2 { get => throw null; }
                public int WindowLog2 { get => throw null; set { } }
            }
            public enum ZLibCompressionStrategy
            {
                Default = 0,
                Filtered = 1,
                HuffmanOnly = 2,
                RunLengthEncoding = 3,
                Fixed = 4,
            }
            public sealed class ZLibDecoder : System.IDisposable
            {
                public ZLibDecoder() => throw null;
                public System.Buffers.OperationStatus Decompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesConsumed, out int bytesWritten) => throw null;
                public void Dispose() => throw null;
                public void Reset() => throw null;
                public static bool TryDecompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten) => throw null;
            }
            public sealed class ZLibEncoder : System.IDisposable
            {
                public System.Buffers.OperationStatus Compress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesConsumed, out int bytesWritten, bool isFinalBlock) => throw null;
                public ZLibEncoder() => throw null;
                public ZLibEncoder(int quality) => throw null;
                public ZLibEncoder(int quality, int windowLog2) => throw null;
                public ZLibEncoder(System.IO.Compression.ZLibCompressionOptions options) => throw null;
                public void Dispose() => throw null;
                public System.Buffers.OperationStatus Flush(System.Span<byte> destination, out int bytesWritten) => throw null;
                public static long GetMaxCompressedLength(long inputLength) => throw null;
                public void Reset() => throw null;
                public static bool TryCompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten) => throw null;
                public static bool TryCompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten, int quality) => throw null;
                public static bool TryCompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten, int quality, int windowLog2) => throw null;
            }
            public sealed class ZLibStream : System.IO.Stream
            {
                public System.IO.Stream BaseStream { get => throw null; }
                public override System.IAsyncResult BeginRead(byte[] buffer, int offset, int count, System.AsyncCallback asyncCallback, object asyncState) => throw null;
                public override System.IAsyncResult BeginWrite(byte[] buffer, int offset, int count, System.AsyncCallback asyncCallback, object asyncState) => throw null;
                public override bool CanRead { get => throw null; }
                public override bool CanSeek { get => throw null; }
                public override bool CanWrite { get => throw null; }
                public override void CopyTo(System.IO.Stream destination, int bufferSize) => throw null;
                public override System.Threading.Tasks.Task CopyToAsync(System.IO.Stream destination, int bufferSize, System.Threading.CancellationToken cancellationToken) => throw null;
                public ZLibStream(System.IO.Stream stream, System.IO.Compression.CompressionLevel compressionLevel) => throw null;
                public ZLibStream(System.IO.Stream stream, System.IO.Compression.CompressionLevel compressionLevel, bool leaveOpen) => throw null;
                public ZLibStream(System.IO.Stream stream, System.IO.Compression.CompressionMode mode) => throw null;
                public ZLibStream(System.IO.Stream stream, System.IO.Compression.CompressionMode mode, bool leaveOpen) => throw null;
                public ZLibStream(System.IO.Stream stream, System.IO.Compression.ZLibCompressionOptions compressionOptions, bool leaveOpen = default(bool)) => throw null;
                protected override void Dispose(bool disposing) => throw null;
                public override System.Threading.Tasks.ValueTask DisposeAsync() => throw null;
                public override int EndRead(System.IAsyncResult asyncResult) => throw null;
                public override void EndWrite(System.IAsyncResult asyncResult) => throw null;
                public override void Flush() => throw null;
                public override System.Threading.Tasks.Task FlushAsync(System.Threading.CancellationToken cancellationToken) => throw null;
                public override long Length { get => throw null; }
                public override long Position { get => throw null; set { } }
                public override int Read(byte[] buffer, int offset, int count) => throw null;
                public override int Read(System.Span<byte> buffer) => throw null;
                public override System.Threading.Tasks.Task<int> ReadAsync(byte[] buffer, int offset, int count, System.Threading.CancellationToken cancellationToken) => throw null;
                public override System.Threading.Tasks.ValueTask<int> ReadAsync(System.Memory<byte> buffer, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public override int ReadByte() => throw null;
                public override long Seek(long offset, System.IO.SeekOrigin origin) => throw null;
                public override void SetLength(long value) => throw null;
                public override void Write(byte[] buffer, int offset, int count) => throw null;
                public override void Write(System.ReadOnlySpan<byte> buffer) => throw null;
                public override System.Threading.Tasks.Task WriteAsync(byte[] buffer, int offset, int count, System.Threading.CancellationToken cancellationToken) => throw null;
                public override System.Threading.Tasks.ValueTask WriteAsync(System.ReadOnlyMemory<byte> buffer, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public override void WriteByte(byte value) => throw null;
            }
            public sealed class ZstandardCompressionOptions
            {
                public bool AppendChecksum { get => throw null; set { } }
                public ZstandardCompressionOptions() => throw null;
                public static int DefaultQuality { get => throw null; }
                public static int DefaultWindowLog2 { get => throw null; }
                public System.IO.Compression.ZstandardDictionary Dictionary { get => throw null; set { } }
                public bool EnableLongDistanceMatching { get => throw null; set { } }
                public static int MaxQuality { get => throw null; }
                public static int MaxWindowLog2 { get => throw null; }
                public static int MinQuality { get => throw null; }
                public static int MinWindowLog2 { get => throw null; }
                public int Quality { get => throw null; set { } }
                public int TargetBlockSize { get => throw null; set { } }
                public int WindowLog2 { get => throw null; set { } }
            }
            public sealed class ZstandardDecoder : System.IDisposable
            {
                public ZstandardDecoder() => throw null;
                public ZstandardDecoder(int maxWindowLog2) => throw null;
                public ZstandardDecoder(System.IO.Compression.ZstandardDecompressionOptions decompressionOptions) => throw null;
                public ZstandardDecoder(System.IO.Compression.ZstandardDictionary dictionary) => throw null;
                public ZstandardDecoder(System.IO.Compression.ZstandardDictionary dictionary, int maxWindowLog2) => throw null;
                public System.Buffers.OperationStatus Decompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesConsumed, out int bytesWritten) => throw null;
                public void Dispose() => throw null;
                public void Reset() => throw null;
                public void SetPrefix(System.ReadOnlyMemory<byte> prefix) => throw null;
                public static bool TryDecompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten) => throw null;
                public static bool TryDecompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten, System.IO.Compression.ZstandardDictionary dictionary) => throw null;
                public static bool TryGetMaxDecompressedLength(System.ReadOnlySpan<byte> data, out long length) => throw null;
            }
            public sealed class ZstandardDecompressionOptions
            {
                public ZstandardDecompressionOptions() => throw null;
                public System.IO.Compression.ZstandardDictionary Dictionary { get => throw null; set { } }
                public int MaxWindowLog2 { get => throw null; set { } }
            }
            public sealed class ZstandardDictionary : System.IDisposable
            {
                public static System.IO.Compression.ZstandardDictionary Create(System.ReadOnlySpan<byte> buffer) => throw null;
                public static System.IO.Compression.ZstandardDictionary Create(System.ReadOnlySpan<byte> buffer, int quality) => throw null;
                public System.ReadOnlyMemory<byte> Data { get => throw null; }
                public void Dispose() => throw null;
                public static byte[] Train(System.ReadOnlySpan<byte> samples, System.ReadOnlySpan<int> sampleLengths, int maxDictionarySize) => throw null;
            }
            public sealed class ZstandardEncoder : System.IDisposable
            {
                public System.Buffers.OperationStatus Compress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesConsumed, out int bytesWritten, bool isFinalBlock) => throw null;
                public ZstandardEncoder() => throw null;
                public ZstandardEncoder(int quality) => throw null;
                public ZstandardEncoder(int quality, int windowLog2) => throw null;
                public ZstandardEncoder(System.IO.Compression.ZstandardCompressionOptions compressionOptions) => throw null;
                public ZstandardEncoder(System.IO.Compression.ZstandardDictionary dictionary) => throw null;
                public ZstandardEncoder(System.IO.Compression.ZstandardDictionary dictionary, int windowLog2) => throw null;
                public void Dispose() => throw null;
                public System.Buffers.OperationStatus Flush(System.Span<byte> destination, out int bytesWritten) => throw null;
                public static long GetMaxCompressedLength(long inputLength) => throw null;
                public void Reset() => throw null;
                public void SetPrefix(System.ReadOnlyMemory<byte> prefix) => throw null;
                public void SetSourceLength(long length) => throw null;
                public static bool TryCompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten) => throw null;
                public static bool TryCompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten, int quality, int windowLog2) => throw null;
                public static bool TryCompress(System.ReadOnlySpan<byte> source, System.Span<byte> destination, out int bytesWritten, System.IO.Compression.ZstandardDictionary dictionary, int windowLog2) => throw null;
            }
            public sealed class ZstandardStream : System.IO.Stream
            {
                public System.IO.Stream BaseStream { get => throw null; }
                public override System.IAsyncResult BeginRead(byte[] buffer, int offset, int count, System.AsyncCallback callback, object state) => throw null;
                public override System.IAsyncResult BeginWrite(byte[] buffer, int offset, int count, System.AsyncCallback callback, object state) => throw null;
                public override bool CanRead { get => throw null; }
                public override bool CanSeek { get => throw null; }
                public override bool CanWrite { get => throw null; }
                public ZstandardStream(System.IO.Stream stream, System.IO.Compression.CompressionLevel compressionLevel) => throw null;
                public ZstandardStream(System.IO.Stream stream, System.IO.Compression.CompressionLevel compressionLevel, bool leaveOpen) => throw null;
                public ZstandardStream(System.IO.Stream stream, System.IO.Compression.CompressionMode mode) => throw null;
                public ZstandardStream(System.IO.Stream stream, System.IO.Compression.CompressionMode mode, bool leaveOpen) => throw null;
                public ZstandardStream(System.IO.Stream stream, System.IO.Compression.CompressionMode mode, System.IO.Compression.ZstandardDictionary dictionary, bool leaveOpen = default(bool)) => throw null;
                public ZstandardStream(System.IO.Stream stream, System.IO.Compression.ZstandardCompressionOptions compressionOptions, bool leaveOpen = default(bool)) => throw null;
                public ZstandardStream(System.IO.Stream stream, System.IO.Compression.ZstandardDecoder decoder, bool leaveOpen = default(bool)) => throw null;
                public ZstandardStream(System.IO.Stream stream, System.IO.Compression.ZstandardDecompressionOptions decompressionOptions, bool leaveOpen = default(bool)) => throw null;
                public ZstandardStream(System.IO.Stream stream, System.IO.Compression.ZstandardEncoder encoder, bool leaveOpen = default(bool)) => throw null;
                protected override void Dispose(bool disposing) => throw null;
                public override System.Threading.Tasks.ValueTask DisposeAsync() => throw null;
                public override int EndRead(System.IAsyncResult asyncResult) => throw null;
                public override void EndWrite(System.IAsyncResult asyncResult) => throw null;
                public override void Flush() => throw null;
                public override System.Threading.Tasks.Task FlushAsync(System.Threading.CancellationToken cancellationToken) => throw null;
                public override long Length { get => throw null; }
                public override long Position { get => throw null; set { } }
                public override int Read(byte[] buffer, int offset, int count) => throw null;
                public override int Read(System.Span<byte> buffer) => throw null;
                public override System.Threading.Tasks.Task<int> ReadAsync(byte[] buffer, int offset, int count, System.Threading.CancellationToken cancellationToken) => throw null;
                public override System.Threading.Tasks.ValueTask<int> ReadAsync(System.Memory<byte> buffer, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public override int ReadByte() => throw null;
                public override long Seek(long offset, System.IO.SeekOrigin origin) => throw null;
                public override void SetLength(long value) => throw null;
                public void SetSourceLength(long length) => throw null;
                public override void Write(byte[] buffer, int offset, int count) => throw null;
                public override void Write(System.ReadOnlySpan<byte> buffer) => throw null;
                public override System.Threading.Tasks.Task WriteAsync(byte[] buffer, int offset, int count, System.Threading.CancellationToken cancellationToken) => throw null;
                public override System.Threading.Tasks.ValueTask WriteAsync(System.ReadOnlyMemory<byte> buffer, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                public override void WriteByte(byte value) => throw null;
            }
        }
    }
}
