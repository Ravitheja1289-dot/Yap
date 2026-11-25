import { hudStateMachine, ModelDownloadProgress } from './hudStateMachine';

export async function runModelStateMachineTest(): Promise<boolean> {
  const initialContext = hudStateMachine.getContext();
  console.assert(Array.isArray(initialContext.models), 'Models list must be an array');
  console.assert(initialContext.models.length >= 3, 'Must have at least 3 models (tiny, base, small)');

  // 1. Check checkModelStatus
  const models = await hudStateMachine.checkModelStatus();
  console.assert(models.length >= 3, 'checkModelStatus should return available models');

  // 2. Test setActiveModel
  hudStateMachine.setActiveModel('tiny.en');
  console.assert(hudStateMachine.getContext().activeModelId === 'tiny.en', 'Active model should switch to tiny.en');

  // 3. Test startModelDownload simulation
  await hudStateMachine.startModelDownload('tiny.en');
  const downloadingContext = hudStateMachine.getContext();
  console.assert(downloadingContext.isDownloadingModel === true, 'isDownloadingModel must be true after start');
  console.assert(downloadingContext.modelDownloadProgress !== null, 'modelDownloadProgress must be non-null');

  // 4. Test cancelModelDownload
  await hudStateMachine.cancelModelDownload();
  const cancelledContext = hudStateMachine.getContext();
  console.assert(cancelledContext.isDownloadingModel === false, 'isDownloadingModel must be false after cancel');
  console.assert(cancelledContext.modelDownloadProgress === null, 'modelDownloadProgress must be null after cancel');

  // 5. Test manual transition for download progress and completion
  const progress: ModelDownloadProgress = {
    model_name: 'Whisper Base',
    downloaded_bytes: 74000000,
    total_bytes: 148000000,
    percent: 50,
    speed_mbps: 12.5,
  };
  hudStateMachine.transition({ type: 'MODEL_DOWNLOAD_PROGRESS', progress });
  console.assert(hudStateMachine.getContext().modelDownloadProgress?.percent === 50, 'Progress percent must be 50');

  hudStateMachine.transition({ type: 'MODEL_DOWNLOAD_COMPLETE', modelId: 'base.en' });
  const completeContext = hudStateMachine.getContext();
  console.assert(completeContext.isDownloadingModel === false, 'isDownloadingModel must be false after complete');
  const baseModel = completeContext.models.find(m => m.id === 'base.en');
  console.assert(baseModel?.installed === true, 'base.en model must be marked installed');

  // 6. Test deleteModel
  await hudStateMachine.deleteModel('small.en');
  const smallModel = hudStateMachine.getContext().models.find(m => m.id === 'small.en');
  console.assert(smallModel?.installed === false, 'small.en model must be marked uninstalled');

  return true;
}
