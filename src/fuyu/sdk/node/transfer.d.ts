export declare const TRANSFER_MAX_BYTES: number
export declare const TRANSFER_MAX_RECORDS: number

export interface TransferSchema {
  readonly service: string
  readonly dataVersion: number
  readonly fields: Readonly<Record<string, 'text' | 'boolean' | 'integer'>>
}

export interface TransferRecord {
  readonly key: string
  readonly body: Readonly<Record<string, string | boolean | number>>
}

interface TransferOrigin {
  readonly service: string
  readonly dataVersion: number
  readonly source: string
}

export interface Transfer extends TransferOrigin {
  readonly format: 1
  readonly records: readonly TransferRecord[]
}

export interface TransferPreview extends TransferOrigin {
  readonly newCount: number
  readonly unchanged: number
  readonly conflicts: readonly string[]
  readonly additions: readonly TransferRecord[]
}

export declare function encodeTransfer(
  schema: TransferSchema, source: string, records: readonly TransferRecord[]
): Uint8Array
export declare function decodeTransfer(
  bytes: Uint8Array, supported: readonly TransferSchema[]
): Transfer
export declare function previewTransfer(
  bytes: Uint8Array, supported: readonly TransferSchema[], current: readonly TransferRecord[]
): TransferPreview
