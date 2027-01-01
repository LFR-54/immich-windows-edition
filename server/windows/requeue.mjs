import { JobName, TranscodePolicy } from '../app/dist/enum.js';
import { MoveRepository } from '../app/dist/repositories/move.repository.js';
import { SystemConfigService } from '../app/dist/services/system-config.service.js';
import { isFacialRecognitionEnabled } from '../app/dist/utils/misc.js';

// Run only after a reset of the private queue. The standard handlers stream
// batches, apply the upstream "missing" predicates and honor feature flags.
export async function requeueMissing(app, jobs) {
  const { machineLearning, ffmpeg, storageTemplate } = await app.get(SystemConfigService).getAdminConfig();
  const moves = app.get(MoveRepository);
  let unresolvedMoves = 0;
  const counts = await jobs.countRecovery(async () => {
    // A restore may also have lost the library-removal job. This is the
    // upstream recovery pass restricted to already soft-deleted libraries.
    await jobs.run({ name: JobName.LibraryDeleteCheck, data: {} });
    let lastTemplate, lastDerivatives;
    for await (const { entityId: id, pathType, ownerId } of moves.streamPending()) {
      if (pathType === 'original' || pathType === 'sidecar') {
        if (!storageTemplate.enabled) { unresolvedMoves++; continue; }
        if (lastTemplate === id) continue;
        lastTemplate = id;
        await jobs.queue({ name: JobName.StorageTemplateMigrationSingle, data: { id } });
      } else if (pathType === 'face' && ownerId) {
        await jobs.queue({ name: JobName.PersonFileMigration, data: { ownerId, personGroupId: id } });
      } else if (['fullsize', 'preview', 'thumbnail', 'encoded_video'].includes(pathType)) {
        if (lastDerivatives === id) continue;
        lastDerivatives = id;
        await jobs.queue({ name: JobName.AssetFileMigration, data: { id } });
      } else {
        unresolvedMoves++;
      }
    }
    const missing = name => jobs.run({ name, data: { force: false } });
    await missing(JobName.AssetExtractMetadataQueueAll);
    await missing(JobName.AssetGenerateThumbnailsQueueAll);
    await missing(JobName.AssetDetectFacesQueueAll);
    await missing(JobName.SmartSearchQueueAll);
    await missing(JobName.OcrQueueAll);
    if (ffmpeg.transcode !== TranscodePolicy.Disabled) await missing(JobName.AssetEncodeVideoQueueAll);
    // The recognition handler waits for thumbnails and detection to complete.
    // It must run in its queue, particularly when indexing is paused.
    if (isFacialRecognitionEnabled(machineLearning)) {
      await jobs.queue({ name: JobName.FacialRecognitionQueueAll, data: { force: false } });
    }
  });
  return { counts, total: Object.values(counts).reduce((a, b) => a + b, 0), unresolvedMoves };
}
