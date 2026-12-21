/**
 * The LAN card's pairing QR code (`lan_pair_qr`; docs/plans/specs/telemetry-lan-view.md,
 * stage 4) as an `<img src>`: a base64 data URL of the SVG Rust drew (ASCII only), never
 * inserted as markup. The main window's CSP allows `data:` images for it.
 */
import type { LanPairQr } from './contract/lan';

export const lanQrSrc = (qr: LanPairQr): string => `data:image/svg+xml;base64,${btoa(qr.svg)}`;
