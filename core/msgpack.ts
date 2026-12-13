const MAX_NESTING_DEPTH = 100;
// MessagePack format bytes. The fix* families encode a value in the low bits.
const Tag = {
  FixMap: 0x80, FixArray: 0x90, FixStr: 0xa0,
  Nil: 0xc0, False: 0xc2, True: 0xc3,
  Bin8: 0xc4, Bin16: 0xc5, Bin32: 0xc6,
  Ext8: 0xc7, Ext16: 0xc8, Ext32: 0xc9,
  Float32: 0xca, Float64: 0xcb,
  Uint8: 0xcc, Uint16: 0xcd, Uint32: 0xce, Uint64: 0xcf,
  Int8: 0xd0, Int16: 0xd1, Int32: 0xd2, Int64: 0xd3,
  FixExt1: 0xd4, FixExt2: 0xd5, FixExt4: 0xd6, FixExt8: 0xd7, FixExt16: 0xd8,
  Str8: 0xd9, Str16: 0xda, Str32: 0xdb,
  Array16: 0xdc, Array32: 0xdd, Map16: 0xde, Map32: 0xdf,
  NegativeFixInt: 0xe0,
} as const;

// The game uses both string field names and numeric card IDs as map keys.
export function unpack(bytes: Uint8Array): any {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const decoder = new TextDecoder();
  let pos = 0;
  function take(n: number) {
    if (n > bytes.length - pos) throw new Error("Truncated MessagePack");
    const start = pos;
    pos += n;
    return start;
  }
  function uint(width: number) {
    const index = take(width);
    if (width === 1) return view.getUint8(index);
    if (width === 2) return view.getUint16(index);
    return view.getUint32(index);
  }
  function read(depth: number): any {
    if (depth > MAX_NESTING_DEPTH) throw new Error("Invalid nesting");
    const tag = uint(1);
    const string = (n: number) => decoder.decode(bytes.subarray(take(n), pos));
    function container(n: number, map: boolean) {
      if (n > bytes.length - pos) throw new Error("Invalid container size");
      if (!map) return Array.from({length:n}, () => read(depth+1));
      const result = Object.create(null);
      for (let i=0;i<n;i++) {
        const key = read(depth+1);
        if (!['number','bigint','string'].includes(typeof key)) throw new Error("Invalid map key");
        result[key] = read(depth+1);
      }
      return result;
    }
    // Extensions carry a type byte before their payload. Replays skip both.
    function skipExtension(length:number) {
      take(1+length);
      return null;
    }
    if (tag<Tag.FixMap) return tag;
    if (tag<Tag.FixArray) return container(tag-Tag.FixMap,true);
    if (tag<Tag.FixStr) return container(tag-Tag.FixArray,false);
    if (tag<Tag.Nil) return string(tag-Tag.FixStr);
    if (tag>=Tag.NegativeFixInt) return tag-0x100;
    switch(tag) {
      case Tag.Nil:return null;
      case Tag.False:return false;
      case Tag.True:return true;
      case Tag.Float32:return view.getFloat32(take(4));
      case Tag.Float64:return view.getFloat64(take(8));
      case Tag.Uint8:case Tag.Uint16:case Tag.Uint32:return uint(2**(tag-Tag.Uint8));
      case Tag.Uint64:case Tag.Int64:{
        const n=tag===Tag.Uint64?view.getBigUint64(take(8)):view.getBigInt64(take(8));
        return n<=Number.MAX_SAFE_INTEGER && n>=Number.MIN_SAFE_INTEGER ? Number(n) : n;
      }
      case Tag.Int8:return view.getInt8(take(1));
      case Tag.Int16:return view.getInt16(take(2));
      case Tag.Int32:return view.getInt32(take(4));
      case Tag.Str8:case Tag.Str16:case Tag.Str32:return string(uint(2**(tag-Tag.Str8)));
      case Tag.Array16:return container(uint(2),false);
      case Tag.Array32:return container(uint(4),false);
      case Tag.Map16:return container(uint(2),true);
      case Tag.Map32:return container(uint(4),true);
      case Tag.Bin8:case Tag.Bin16:case Tag.Bin32:{
        const n=uint(2**(tag-Tag.Bin8));
        return bytes.subarray(take(n),pos);
      }
      case Tag.Ext8:case Tag.Ext16:case Tag.Ext32:
        return skipExtension(uint(2**(tag-Tag.Ext8)));
      case Tag.FixExt1:case Tag.FixExt2:case Tag.FixExt4:case Tag.FixExt8:case Tag.FixExt16:
        return skipExtension(2**(tag-Tag.FixExt1));
      default:throw new Error("Unsupported MessagePack tag "+tag);
    }
  }
  const value=read(0);
  if(pos!==bytes.length) throw new Error("Trailing replay bytes");
  return value;
}
