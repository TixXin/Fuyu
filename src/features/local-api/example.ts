export type LocalApiExampleInput = { url: string; configPath: string; windows: boolean; notify?: boolean; activity?: boolean };

const NOTICE = '{"source":"demo","name":"Demo","title":"Hello from the local API"}';
const ACTIVITY = '{"source":"demo","name":"Demo","title":"Hello from the local API","progress":0.5,"buttons":[{"id":"ok","label":"OK"}]}';

export function localApiExample({ url, configPath, windows, notify = false, activity = false }: LocalApiExampleInput): string {
  if (windows) {
    const headers = '-Headers @{ Authorization = "Bearer $($config.token)" }';
    if (activity) {
      return [
        `$config = Get-Content "${configPath}" | ConvertFrom-Json`,
        `Invoke-RestMethod "${url}/activities/demo" -Method Put ${headers} -ContentType "application/json" -Body '${ACTIVITY}'`,
        `Invoke-RestMethod "${url}/activities/demo/wait" ${headers}`,
      ].join("\n");
    }
    return [
      `$config = Get-Content "${configPath}" | ConvertFrom-Json`,
      notify
        ? `Invoke-RestMethod "${url}/notify" -Method Post ${headers} -ContentType "application/json" -Body '${NOTICE}'`
        : `Invoke-RestMethod "${url}/health" ${headers}`,
    ].join("\n");
  }
  const token = `TOKEN=$(sed -n 's/.*"token": *"\\([^"]*\\)".*/\\1/p' "${configPath}")`;
  if (activity) {
    return [
      token,
      `curl -X PUT -H "Authorization: Bearer $TOKEN" -d '${ACTIVITY}' ${url}/activities/demo`,
      `curl -H "Authorization: Bearer $TOKEN" ${url}/activities/demo/wait`,
    ].join("\n");
  }
  return [
    token,
    notify
      ? `curl -X POST -H "Authorization: Bearer $TOKEN" -d '${NOTICE}' ${url}/notify`
      : `curl -H "Authorization: Bearer $TOKEN" ${url}/health`,
  ].join("\n");
}
