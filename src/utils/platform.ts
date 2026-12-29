export function isMacOS(): boolean {
  if (typeof navigator === "undefined") return false;
  return /Mac|iPhone|iPad|iPod/i.test(
    navigator.platform || navigator.userAgent,
  );
}

export function isWindows(): boolean {
  return typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent);
}

export function isLinux(): boolean {
  return (
    typeof navigator !== "undefined" &&
    /Linux/i.test(navigator.userAgent) &&
    !/Android/i.test(navigator.userAgent)
  );
}

/** What people on this system call the place where passwords are kept. */
export function keyStoreName(): string {
  if (isMacOS()) return "Keychain";
  return isLinux() ? "login keyring" : "Windows DPAPI";
}
