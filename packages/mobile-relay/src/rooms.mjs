import { CLOSE_CODE } from './protocol.mjs';

export class RoomRegistry {
  constructor(config, rateLimiter) {
    this.config = config;
    this.rateLimiter = rateLimiter;
    this.rooms = new Map();
    this.activity = new Map();
  }

  get size() {
    return this.rooms.size;
  }

  join(peer, join, authResult) {
    let room = this.rooms.get(join.roomId);
    if (!room) {
      if (this.rooms.size >= this.config.maxRooms) {
        return {
          ok: false,
          code: 'ROOM_CAPACITY',
          closeCode: CLOSE_CODE.CAPACITY_EXCEEDED,
          message: 'relay room capacity reached',
        };
      }
      room = new Map();
      this.rooms.set(join.roomId, room);
    }

    const existingSameDevice = room.get(join.deviceId);
    if (existingSameDevice) {
      room.delete(join.deviceId);
      existingSameDevice.replaced = true;
      existingSameDevice.ws.close(CLOSE_CODE.CONFLICT, 'replaced by newer connection');
    }

    if (join.role === 'desktop') {
      for (const member of room.values()) {
        if (member.role === 'desktop') {
          return {
            ok: false,
            code: 'DESKTOP_CONFLICT',
            closeCode: CLOSE_CODE.CONFLICT,
            message: 'desktop already active in room',
          };
        }
      }
    }

    const maxPeers = authResult.limits.maxPeersPerRoom ?? this.config.maxPeersPerRoom;
    if (room.size >= maxPeers) {
      if (room.size === 0) {
        this.rooms.delete(join.roomId);
      }
      return {
        ok: false,
        code: 'ROOM_FULL',
        closeCode: CLOSE_CODE.CAPACITY_EXCEEDED,
        message: 'room peer limit reached',
      };
    }

    const existingPeers = [];
    const joinNotice = JSON.stringify({
      type: 'peer-joined',
      deviceId: join.deviceId,
      role: join.role,
    });
    for (const member of room.values()) {
      existingPeers.push({ deviceId: member.deviceId, role: member.role });
      member.ws.sendText(joinNotice);
    }

    peer.roomId = join.roomId;
    peer.deviceId = join.deviceId;
    peer.role = join.role;
    peer.tier = authResult.tier;
    peer.limits = authResult.limits;
    peer.joined = true;
    peer.joining = false;
    room.set(join.deviceId, peer);
    this.activity.set(join.roomId, Date.now());

    return { ok: true, existingPeers };
  }

  remove(peer) {
    if (!peer.roomId || !peer.deviceId) {
      return;
    }
    const room = this.rooms.get(peer.roomId);
    if (!room || room.get(peer.deviceId) !== peer) {
      return;
    }
    room.delete(peer.deviceId);
    this.rateLimiter.clearPeer(peer.peerKey);

    const notice = JSON.stringify({
      type: 'peer-left',
      deviceId: peer.deviceId,
      role: peer.role,
    });
    for (const other of room.values()) {
      other.ws.sendText(notice);
    }

    if (room.size === 0) {
      this.rooms.delete(peer.roomId);
      this.activity.delete(peer.roomId);
      this.rateLimiter.clearRoom(peer.roomId);
    }
  }

  forwardCipher(peer, envelope) {
    const room = this.rooms.get(peer.roomId);
    if (!room) {
      return;
    }

    this.activity.set(peer.roomId, Date.now());
    const outbound = JSON.stringify({
      ...envelope,
      from: peer.deviceId,
    });

    if (envelope.to) {
      const target = room.get(envelope.to);
      if (!target || target === peer) {
        peer.ws.sendText(
          JSON.stringify({
            type: 'error',
            code: 'PEER_NOT_FOUND',
            to: envelope.to,
            message: 'target peer is not connected',
          }),
        );
        return;
      }
      target.ws.sendText(outbound);
      return;
    }

    for (const member of room.values()) {
      if (member !== peer) {
        member.ws.sendText(outbound);
      }
    }
  }

  forwardBinary(peer, payload) {
    const room = this.rooms.get(peer.roomId);
    if (!room) {
      return;
    }
    this.activity.set(peer.roomId, Date.now());
    for (const member of room.values()) {
      if (member !== peer) {
        member.ws.sendBinary(payload);
      }
    }
  }

  idlePeers(idleMs, now = Date.now()) {
    const peers = [];
    for (const [roomId, room] of this.rooms) {
      if (now - (this.activity.get(roomId) ?? now) >= idleMs) {
        peers.push(...room.values());
      }
    }
    return peers;
  }

  clear() {
    this.rooms.clear();
    this.activity.clear();
  }
}
