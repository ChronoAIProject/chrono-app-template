// HTTP success alone does not confirm that the capture endpoint accepted an event.
export async function requireCaptureReceipt(response: Response) {
  const status = response.ok ? (await response.json().catch(() => null))?.status : null
  if (status !== 1 && status !== 'Ok') throw new Error('Capture unavailable')
}
