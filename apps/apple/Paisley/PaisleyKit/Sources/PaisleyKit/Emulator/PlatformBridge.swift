import Foundation
import WinceFFI

// The WcePlatform callback table (wince.h) over an EmulatorHost. Callbacks are C function pointers, so they reach
// the host through the `user` pointer and capture nothing. Strings arrive as UTF-8 (ptr, len), not NUL-terminated.

private func host(_ user: UnsafeMutableRawPointer?) -> EmulatorHost {
    Unmanaged<EmulatorHost>.fromOpaque(user!).takeUnretainedValue()
}

private func text(_ p: UnsafePointer<CChar>?, _ n: Int) -> String {
    guard let p, n > 0 else { return "" }
    return String(decoding: UnsafeRawBufferPointer(start: p, count: n), as: UTF8.self)
}

/// The needed-length protocol: copy `data` only if it fits, and always return how many bytes it needs.
private func copyOut(_ data: Data, _ out: UnsafeMutablePointer<UInt8>?, _ cap: Int) -> Int32 {
    if let out, data.count <= cap { data.copyBytes(to: out, count: data.count) }
    return Int32(clamping: data.count)
}

private func fontRequest(_ face: UnsafePointer<CChar>?, _ len: Int, _ height: Int32, _ weight: Int32, _ italic: Int32) -> FontRasterizer.Request {
    FontRasterizer.Request(face: text(face, len), height: height, weight: weight, italic: italic != 0)
}

/// A WcePlatform whose `user` is `h` (unretained: the caller keeps `h` alive until wce_emu_free).
func makePlatform(for h: EmulatorHost) -> WcePlatform {
    var t = WcePlatform()
    t.user = Unmanaged.passUnretained(h).toOpaque()
    t.log = { u, level, s, sl, m, ml in host(u).log(level: level, source: text(s, sl), message: text(m, ml)) }
    t.now_ms = { u in host(u).nowMs() }
    t.wall_ms = { u in host(u).wallMs() }
    t.tz_offset_min = { u in host(u).tzOffsetMin() }

    t.fs_stat = { u, mount, rel, len, out in
        guard let out, let s = host(u).fs.stat(mount, text(rel, len)) else { return 0 }
        let raw = UnsafeMutableRawPointer(out)
        raw.storeBytes(of: UInt32(s.isDir ? 1 : 0).littleEndian, toByteOffset: HostConstants.statOffsetIsDir, as: UInt32.self)
        raw.storeBytes(of: s.attributes.littleEndian, toByteOffset: HostConstants.statOffsetAttributes, as: UInt32.self)
        raw.storeBytes(of: s.size, toByteOffset: HostConstants.statOffsetSize, as: Double.self)
        raw.storeBytes(of: s.ctime, toByteOffset: HostConstants.statOffsetCtime, as: Double.self)
        raw.storeBytes(of: s.mtime, toByteOffset: HostConstants.statOffsetMtime, as: Double.self)
        raw.storeBytes(of: s.atime, toByteOffset: HostConstants.statOffsetAtime, as: Double.self)
        return 1
    }
    t.fs_list = { u, mount, rel, len, out, cap in
        guard let json = host(u).fs.listJSON(mount, text(rel, len)) else { return -1 }
        return copyOut(json, out, cap)
    }
    t.fs_open = { u, mount, rel, len, flags in host(u).fs.open(mount, text(rel, len), flags: flags) }
    t.fs_read = { u, fd, pos, buf, len in
        guard let buf else { return -1 }
        return host(u).fs.read(fd, pos: pos, into: buf, count: len)
    }
    t.fs_write = { u, fd, pos, buf, len in
        guard let buf else { return -1 }
        return host(u).fs.write(fd, pos: pos, from: buf, count: len)
    }
    t.fs_size = { u, fd in host(u).fs.size(fd) }
    t.fs_truncate = { u, fd, len in host(u).fs.truncate(fd, length: len) ? 1 : 0 }
    t.fs_flush = { u, fd in host(u).fs.flush(fd) }
    t.fs_close = { u, fd in host(u).fs.close(fd) }
    t.fs_mkdir = { u, mount, rel, len in host(u).fs.mkdir(mount, text(rel, len)) ? 1 : 0 }
    t.fs_remove = { u, mount, rel, len in host(u).fs.remove(mount, text(rel, len)) ? 1 : 0 }
    t.fs_rmdir = { u, mount, rel, len in host(u).fs.rmdir(mount, text(rel, len)) ? 1 : 0 }
    t.fs_rename = { u, mount, from, fl, to, tl in host(u).fs.rename(mount, from: text(from, fl), to: text(to, tl)) ? 1 : 0 }
    t.fs_set_times = { u, mount, rel, len, c, a, m in
        host(u).fs.setTimes(mount, text(rel, len), ctime: c, atime: a, mtime: m) ? 1 : 0
    }

    t.storage_get = { u, key, len, out, cap in
        guard let v = host(u).store.get(text(key, len)) else { return -1 }
        return copyOut(v, out, cap)
    }
    t.storage_set = { u, key, len, data, dl in
        let v = data.map { Data(bytes: $0, count: dl) } ?? Data()
        host(u).store.set(text(key, len), v)
    }

    t.present = { u, w, h, rgba, len, _, _, _, _ in
        guard let rgba else { return }
        host(u).present(width: Int(w), height: Int(h), rgba: rgba, count: len)
    }

    t.audio_play = { u, id, wav, len, loop in
        guard let wav else { return }
        host(u).audio.play(id: id, wav: Data(bytes: wav, count: len), loop: loop != 0)
    }
    t.audio_stop = { u, id in host(u).audio.stop(id: id == WCE_AUDIO_ALL ? nil : UInt32(bitPattern: id)) }
    t.audio_volume = { u, v in host(u).audio.setVolume(v) }

    t.font_metrics = { u, face, len, height, weight, italic, out in
        guard let out else { return }
        let m = host(u).fonts.metrics(fontRequest(face, len, height, weight, italic))
        let values = [m.ascent, m.descent, m.internalLeading, m.avgCharWidth, m.maxCharWidth]
        for (i, v) in values.prefix(HostConstants.fontMetricsCount).enumerated() { out[i] = v }
    }
    t.font_glyph = { u, face, len, height, weight, italic, ch, out, cap in
        guard let g = host(u).fonts.glyph(fontRequest(face, len, height, weight, italic), scalar: ch) else { return -1 }
        return copyOut(g, out, cap)
    }

    t.emit = { u, json, len in
        guard let json, len > 0 else { return }
        host(u).emit(json: Data(bytes: json, count: len))
    }

    t.wave_open = { u, id, channels, rate in host(u).audio.streams.open(id: id, channels: channels, rate: rate) }
    t.wave_write = { u, id, pcm, len in
        guard let pcm, len > 0 else { return }
        host(u).audio.streams.write(id: id, pcm: Data(bytes: pcm, count: len))
    }
    t.wave_reset = { u, id in host(u).audio.streams.reset(id: id) }
    t.wave_close = { u, id in host(u).audio.streams.close(id: id) }

    t.host_call = { u, id, dll, dl, name, nl, args, out in
        guard let args, let out, let runtime = host(u).hostDlls else { return WCE_HOST_CALL_MISSING }
        return runtime.call(id: id, dll: text(dll, dl), name: text(name, nl), args: args, out: out)
    }
    t.host_next = { u, id, value in host(u).hostDlls?.next(id: id, ret: value) }
    return t
}
