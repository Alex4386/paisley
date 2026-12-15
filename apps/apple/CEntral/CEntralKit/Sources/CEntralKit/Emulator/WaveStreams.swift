import AVFoundation
import Foundation

/// wave_open / wave_write / wave_reset / wave_close: waveOut streams of interleaved s16le PCM. The emulator keeps
/// time itself, so each stream is an AVAudioPlayerNode that plays what it is given back to back (and at once when it
/// has run dry). Calls arrive on the emulator thread and run in order on a private queue.
final class WaveStreams {
    private struct Stream {
        let node: AVAudioPlayerNode
        let format: AVAudioFormat
    }

    private let engine = AVAudioEngine()
    private let queue = DispatchQueue(label: "CEntral.waveOut")
    private var streams: [UInt32: Stream] = [:]
    private var volume: Float = 1
    private static let validChannels: ClosedRange<UInt32> = 1...2
    /// Rates a stream may ask for; anything else is a broken WAVEFORMATEX.
    private static let validRates: ClosedRange<UInt32> = 1...384_000
    private static let sampleScale = Float(Int16.max) + 1

    func open(id: UInt32, channels: UInt32, rate: UInt32) {
        guard Self.validChannels.contains(channels), Self.validRates.contains(rate),
              let format = AVAudioFormat(standardFormatWithSampleRate: Double(rate), channels: channels)
        else { return }
        queue.async { [self] in
            detach(id)
            let node = AVAudioPlayerNode()
            engine.attach(node)
            engine.connect(node, to: engine.mainMixerNode, format: format)
            node.volume = volume
            if !engine.isRunning { try? engine.start() }
            guard engine.isRunning else { engine.detach(node); return }
            node.play()
            streams[id] = Stream(node: node, format: format)
        }
    }

    func write(id: UInt32, pcm: Data) {
        queue.async { [self] in
            guard let s = streams[id], let buffer = Self.buffer(pcm, format: s.format) else { return }
            s.node.scheduleBuffer(buffer)
            if !s.node.isPlaying { s.node.play() }
        }
    }

    /// Drops everything the stream has queued or is playing.
    func reset(id: UInt32) {
        queue.async { [self] in
            guard let s = streams[id] else { return }
            s.node.stop()
            s.node.play()
        }
    }

    func close(id: UInt32) {
        queue.async { [self] in detach(id) }
    }

    func closeAll() {
        queue.async { [self] in
            for id in Array(streams.keys) { detach(id) }
            engine.stop()
        }
    }

    func setVolume(_ v: Float) {
        queue.async { [self] in
            volume = v
            streams.values.forEach { $0.node.volume = v }
        }
    }

    private func detach(_ id: UInt32) {
        guard let s = streams.removeValue(forKey: id) else { return }
        s.node.stop()
        engine.detach(s.node)
    }

    /// Interleaved s16le -> the node's deinterleaved float format. Trailing bytes of a partial frame are dropped.
    private static func buffer(_ pcm: Data, format: AVAudioFormat) -> AVAudioPCMBuffer? {
        let channels = Int(format.channelCount)
        let frames = pcm.count / (HostConstants.waveBytesPerSample * channels)
        guard frames > 0,
              let buf = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(frames)),
              let out = buf.floatChannelData
        else { return nil }
        buf.frameLength = AVAudioFrameCount(frames)
        pcm.withUnsafeBytes { raw in
            for f in 0..<frames {
                for c in 0..<channels {
                    let offset = (f * channels + c) * HostConstants.waveBytesPerSample
                    let sample = Int16(littleEndian: raw.loadUnaligned(fromByteOffset: offset, as: Int16.self))
                    out[c][f] = Float(sample) / sampleScale
                }
            }
        }
        return buf
    }
}
