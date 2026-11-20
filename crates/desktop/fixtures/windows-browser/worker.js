function connect(){
  let port=chrome.runtime.connectNative('com.8bit.bitwarden');
  port.onMessage.addListener(message=>{console.log('NATIVE_REPLY',JSON.stringify(message));if(message.command==='connected')port.postMessage({command:'browserIntegrationProbe',value:'synthetic'});});
  port.onDisconnect.addListener(()=>console.log('NATIVE_DISCONNECT',chrome.runtime.lastError?.message));
}
chrome.runtime.onInstalled.addListener(connect);
chrome.runtime.onStartup.addListener(connect);
setTimeout(connect,1500);
