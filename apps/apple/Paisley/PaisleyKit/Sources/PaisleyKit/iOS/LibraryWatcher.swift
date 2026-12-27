#if os(iOS)
import Foundation

/// Rescans the library when the Documents folder changes while the app is open: a folder dragged in from the Finder
/// (a connected iPhone's Files tab) or saved by the Files app shows up without leaving the app. Only the folder's own
/// entries are watched (a kqueue on its descriptor); a copy still in progress shows up once it starts, and the device's
/// profile is read again when the copy is done (reloads are coalesced).
final class LibraryWatcher {
    static let shared = LibraryWatcher()

    private var source: DispatchSourceFileSystemObject?
    private var pending: DispatchWorkItem?

    /// Starts watching ProfileLibrary.root (once).
    func start() {
        guard source == nil else { return }
        let fd = open(ProfileLibrary.root.path, O_EVTONLY)
        guard fd >= 0 else { return }
        let s = DispatchSource.makeFileSystemObjectSource(fileDescriptor: fd, eventMask: [.write, .rename, .delete], queue: .main)
        s.setEventHandler { [weak self] in self?.changed() }
        s.setCancelHandler { close(fd) }
        s.resume()
        source = s
    }

    private func changed() {
        pending?.cancel()
        let work = DispatchWorkItem { ProfileLibrary.shared.reload() }
        pending = work
        DispatchQueue.main.asyncAfter(deadline: .now() + HostConstants.libraryReloadDelay, execute: work)
    }
}
#endif
