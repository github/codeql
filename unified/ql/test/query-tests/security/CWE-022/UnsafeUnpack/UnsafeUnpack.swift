
// --- stubs ---

struct URL
{
	init?(string: String) {}
	init(fileURLWithPath: String) {}
}

class Zip {
    class func unzipFile(_ zipFilePath: URL, destination: URL, overwrite: Bool, password: String?, progress: ((_ progress: Double) -> ())? = nil, fileOutputHandler: ((_ unzippedFile: URL) -> Void)? = nil) throws {}
}

class NSObject {
}

class Progress : NSObject {

}

class FileManager : NSObject {
    func unzipItem(at sourceURL: URL, to destinationURL: URL, skipCRC32: Bool = false,
                         progress: Progress? = nil, pathEncoding: String.Encoding? = nil) throws  {}
}

protocol DataProtocol { }
class Data : DataProtocol {
    struct ReadingOptions : OptionSet { let rawValue: Int }
    struct WritingOptions : OptionSet { let rawValue: Int }

    init<S>(_ elements: S) { count = 0 }
	init(contentsOf: URL, options: ReadingOptions) { count = 0 }
    func write(to: URL, options: Data.WritingOptions = []) {}

	var count: Int
}

extension String {

    struct Encoding {
		var rawValue: UInt

		init(rawValue: UInt) { self.rawValue = rawValue }

		static let ascii = Encoding(rawValue: 1)
	}
    init(contentsOf url: URL) throws {
        self.init("")
    }
}

// --- tests ---

func testUnsafeUnpackQhelpExample1ZipBad(at sourcePath: String, to destinationPath: String) {
    do {
        let remoteURL = URL(string: "https://example.com/")!
        let source  = URL(fileURLWithPath: sourcePath)
        let destination = URL(fileURLWithPath: destinationPath)

        // Malicious zip is downloaded
        try Data(contentsOf: remoteURL).write(to: source) // $ Source

        let fileManager = FileManager()
        // Malicious zip is unpacked; Zip 2.1.2 does not validate archive entry paths
        try Zip.unzipFile(source, destination: destination, overwrite: true, password: nil) // $ Alert
        } catch {
        }
    }
}

func testUnsafeUnpackQhelpExample2ZipArchiveGood(at sourcePath: String, to destinationPath: String) {
    do {
        let remoteURL = URL(string: "https://example.com/")!
        let source  = URL(fileURLWithPath: sourcePath)

        // Malicious zip is downloaded
        try Data(contentsOf: remoteURL).write(to: source)

        // ZipArchive validates paths and symlinks
        try SSZipArchive.unzipFile(atPath: sourcePath, toDestination: destinationPath, delegate: nil)
        } catch {
        }
    }
}

func testUnsafeUnpackZipFoundationBad(at sourcePath: String, to destinationPath: String) {
    do {
        let remoteURL = URL(string: "https://example.com/")!
        let source  = URL(fileURLWithPath: sourcePath)
        let destination = URL(fileURLWithPath: destinationPath)

        // Malicious zip is downloaded
        try Data(contentsOf: remoteURL).write(to: source) // $ Source

        let fileManager = FileManager()
        // Malicious zip is unpacked; older versions of ZIPFoundation allow symlink path traversal
        try fileManager.unzipItem(at:source, to: destination) // $ Alert
        } catch {
        }
    }
}

func testTrustedArchive() throws {
    let source = URL(fileURLWithPath: "/trusted.zip")
    let destination = URL(fileURLWithPath: "/destination")

    // write known data to `source`
    Data([0x50, 0x4b]).write(to: source)

    // unzip known data (safe)
    try Zip.unzipFile(source, destination: destination, overwrite: true, password: nil)
    try FileManager().unzipItem(at: source, to: destination)
}

func testUnrelatedArchive() throws {
    let remoteURL = URL(string: "https://example.com/")!
    let downloadedArchive = URL(fileURLWithPath: "/downloaded.zip")
    let trustedArchive = URL(fileURLWithPath: "/trusted.zip")

    // write tainted data to `downloadedArchive`
    Data(contentsOf: remoteURL, options: []).write(to: downloadedArchive)

    // unzip `trustedArchive` over `downloadedArchive` (safe)
    try Zip.unzipFile(trustedArchive, destination: downloadedArchive, overwrite: true, password: nil)
    try FileManager().unzipItem(at: trustedArchive, to: downloadedArchive)
}

func testStoredDownloadWithExplicitWritingOptions() throws {
    let remoteURL = URL(string: "https://example.com/archive.zip")!
    let archive = URL(fileURLWithPath: "/downloaded.zip")
    let destination = URL(fileURLWithPath: "/destination")
    let data = Data(contentsOf: remoteURL, options: []) // $ Source

    try Zip.unzipFile(archive, destination: destination, overwrite: true, password: nil)

    // write previously read tainted data to `archive`
    data.write(to: archive, options: [])

    // unzip tainted data
    try Zip.unzipFile(archive, destination: destination, overwrite: true, password: nil) // $ Alert
}
