// Separate from MetadataRepository's instance. Used for RAW previews and server information.
import { ExifTool } from 'exiftool-vendored';
export * from 'exiftool-vendored';
export const exiftool = new ExifTool({ maxProcs: 1, maxIdleMsPerProcess: 10_000, onIdleIntervalMillis: 2500 });
