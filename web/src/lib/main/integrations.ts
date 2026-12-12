/**
 * Las formas de los tokens del MCP, del lado del navegador. Espejo de lo que sirve
 * `GET /api/me/tokens` (`crates/praxis-api/src/modules/tokens.rs`).
 */

export type PatScope = 'read' | 'write' | 'delete';

/** Un token tal y como se lista. Nunca trae el token. */
export interface PersonalTokenView {
  id: string;
  name: string;
  organizationId: string;
  organizationName?: string;
  /** Lo único legible del token: `prx_` + 4 caracteres. */
  prefix: string;
  scopes: PatScope[];
  expiresAt: string | null;
  lastUsedAt: string | null;
  /** La API solo lista los vivos, así que normalmente no viene. */
  revokedAt?: string | null;
  createdAt: string;
}

/** ¿Sigue valiendo? Ni revocado ni caducado. */
export function tokenVivo(token: PersonalTokenView, ahora = Date.now()): boolean {
  return !token.revokedAt && (!token.expiresAt || Date.parse(token.expiresAt) > ahora);
}

/** Un agente de IA conectado por OAuth: vale para una organización y unos permisos. */
export interface McpConnectionView {
  id: string;
  clientName: string;
  clientId: string;
  organizationId: string;
  organizationName: string;
  scopes: PatScope[];
  createdAt: string;
  lastUsedAt: string | null;
}
