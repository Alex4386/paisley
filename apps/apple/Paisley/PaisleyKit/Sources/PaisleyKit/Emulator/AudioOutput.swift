import AVFoundation
import Foundation

/// audio_play / audio_stop / audio_volume: complete RIFF WAVE files played with AVAudioPlayer. Calls arrive on the
/// emulator thread and are handled on the main thread. Streamed waveOut audio is in `streams`.
final class AudioOutput {
    let streams = WaveStreams()
    private var players: [UInt32: AVAudioPlayer] = [:]
    private var volume: Float = 1
    /// CE waveOutSetVolume: low word = left channel, high word = right channel, 0xFFFF = full.
    private static let channelMax: Float = 0xFFFF
    private static let channelMask: UInt32 = 0xFFFF

    init() {
        #if os(iOS)
        try? AVAudioSession.sharedInstance().setCategory(.playback, options: [.mixWithOthers, .duckOthers])
        try? AVAudioSession.sharedInstance().setActive(true)
        #endif
    }

    func play(id: UInt32, wav: Data, loop: Bool) {
        DispatchQueue.main.async { [self] in
            players[id]?.stop()
            guard let p = try? AVAudioPlayer(data: wav) else { players[id] = nil; return }
            p.numberOfLoops = loop ? -1 : 0
            p.volume = volume
            p.play()
            players[id] = p
            players = players.filter { $0.key == id || $0.value.isPlaying }
        }
    }

    /// nil = every sound.
    func stop(id: UInt32?) {
        DispatchQueue.main.async { [self] in
            if let id {
                players.removeValue(forKey: id)?.stop()
            } else {
                players.values.forEach { $0.stop() }
                players.removeAll()
            }
        }
    }

    func setVolume(_ v: UInt32) {
        let left = Float(v & Self.channelMask) / Self.channelMax
        let right = Float((v >> 16) & Self.channelMask) / Self.channelMax
        let average = (left + right) / 2
        streams.setVolume(average)
        DispatchQueue.main.async { [self] in
            volume = average
            players.values.forEach { $0.volume = volume }
        }
    }
}
