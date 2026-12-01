import Foundation
import Zip

func unzipFile(at sourcePath: String, to destinationPath: String) {
    do {
        let remoteURL = URL(string: "https://example.com/")!
        let source  = URL(fileURLWithPath: sourcePath)
        let destination = URL(fileURLWithPath: destinationPath)

        // Malicious zip is downloaded
        try Data(contentsOf: remoteURL).write(to: source)

        let fileManager = FileManager()
        // Malicious zip is unpacked; Zip 2.1.2 does not validate archive entry paths
        try Zip.unzipFile(source, destination: destination, overwrite: true, password: nil)
        } catch {
        }
    }
}
