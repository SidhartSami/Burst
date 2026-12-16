import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import { createServer } from 'node:net';

const size = 16384;
const pieces = Array.from({length:18}, (_, i) => Buffer.alloc(size, i+1));
const sha1 = data => createHash('sha1').update(data).digest();

export async function torrentPeers(tracker, onTracker) {
  const info = Buffer.concat([
    Buffer.from('d5:filesld6:lengthi16384e4:pathl5:a.bineed6:lengthi262144e4:pathl5:z.bineed6:lengthi16384e4:pathl8:skip.bineee4:name8:priority12:piece lengthi16384e6:pieces360:'),
    ...pieces.map(sha1), Buffer.from('e'),
  ]);
  const hash = sha1(info);
  const requests = [];
  const sockets = new Set();
  const servers = [];
  const clients = process.platform === 'linux' ? ['127.0.0.1','127.0.0.2'] : ['127.0.0.1'];
  function send(socket, id, payload = Buffer.alloc(0)) {
    const header = Buffer.alloc(5);
    header.writeUInt32BE(payload.length+1);
    header[4] = id;
    socket.write(Buffer.concat([header,payload]));
  }
  function close() {
    for (const socket of sockets) socket.destroy();
    for (const server of servers) server.close();
  }
  try {
    for(let i=0;i<clients.length;i++) {
      const server = createServer(socket => {
        sockets.add(socket);
        socket.on('close', () => sockets.delete(socket));
        socket.on('error', () => socket.destroy());
        let data = Buffer.alloc(0);
        let saidHello = false;
        socket.on('data', packet => {
          data = Buffer.concat([data,packet]);
          if (!saidHello && data.length >= 68) {
            assert.deepEqual(data.subarray(28,48),hash);
            const reply=Buffer.from(data.subarray(0,68));
            reply.fill(0,20,28);
            reply.fill(65+i,48);
            socket.write(reply);
            const bitfield = clients.length === 1 ? [255, 255, 192] : i === 0 ? [255, 128, 64] : [0, 127, 192];
            send(socket,5,Buffer.from(bitfield));
            send(socket,1);
            saidHello=true;
            data=data.subarray(68);
          }
          while(saidHello && data.length>=4 && data.length>=4+data.readUInt32BE()) {
            const length=data.readUInt32BE();
            if(length===13 && data[4]===6) {
              const piece=data.readUInt32BE(5), offset=data.readUInt32BE(9), count=data.readUInt32BE(13);
              requests.push({piece,source:socket.remoteAddress});
              const reply=Buffer.concat([data.subarray(5,13),pieces[piece].subarray(offset,offset+count)]);
              setTimeout(()=>{if(!socket.destroyed)send(socket,7,reply)},30);
            }
            data=data.subarray(4+length);
          }
        });
      });
      servers.push(server);
      server.listen(0,'127.0.0.1');
      await once(server,'listening');
    }
    const compact=Buffer.alloc(6*servers.length);
    servers.forEach((server,i)=>{
      compact.set([127,0,0,1],6*i);
      compact.writeUInt16BE(server.address().port,6*i+4);
    });
    onTracker(Buffer.concat([Buffer.from('d8:completei2e10:incompletei0e8:intervali5e5:peers'+compact.length+':'),compact,Buffer.from('e')]));
    const torrent=Buffer.concat([Buffer.from('d8:announce'+Buffer.byteLength(tracker)+':'+tracker+'4:info'),info,Buffer.from('e')]);
    return {torrent,clients,requests,close,expected:Buffer.concat(pieces.slice(1,17))};
  } catch (error) {
    close();
    throw error;
  }
}
