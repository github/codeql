import Foundation
import ZipArchive

func unzipFile(at sourcePath: String, to destinationPath: String) {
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
