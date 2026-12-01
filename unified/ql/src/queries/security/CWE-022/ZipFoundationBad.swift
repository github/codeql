import Foundation
import ZIPFoundation

func unzipFile(at sourcePath: String, to destinationPath: String) {
    do {
        let remoteURL = URL(string: "https://example.com/")!
        let source  = URL(fileURLWithPath: sourcePath)
        let destination = URL(fileURLWithPath: destinationPath)

        // Malicious zip is downloaded
        try Data(contentsOf: remoteURL).write(to: source)

        let fileManager = FileManager()
        // Malicious zip is unpacked; older versions of ZIPFoundation allow symlink path traversal
        try fileManager.unzipItem(at:source, to: destination)
        } catch {
        }
    }
}
