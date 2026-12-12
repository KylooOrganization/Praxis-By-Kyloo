'use client';

import {
  crearTokenAction,
  permitirMcpAction,
  revocarConexionAction,
  revocarTokenAction,
} from '@/app/(privado)/main/integrations/actions';
import { CREAR_TOKEN_INITIAL_STATE, NOTIFICATION_INITIAL_STATE } from '@/lib/main/action-state';
import { type McpConnectionView, type PersonalTokenView, tokenVivo } from '@/lib/main/integrations';
import { Button, FloatingLabelInput, FloatingLabelSelect, useAccion } from '@praxis/commons';
import { type FormEvent, type ReactNode, useState } from 'react';
import { GuiaOAuth } from './GuiaOAuth';

/**
 * El MCP de Praxis: lo que ve cada persona en Integraciones.
 *
 * Una sola columna, en el orden en que se hace: (1) crear el token, (2) pegar el
 * código en el agente y (3) gestionar los tokens. La explicación larga —cómo
 * comprobar y cómo quitar— queda plegada: se necesita una vez.
 *
 * 🔴 **El código de conexión sale ya con el token dentro**, recién creado:
 * copiar y pegar, sin sustituir nada. Por eso el estado de la creación vive aquí
 * arriba y lo comparten los pasos 1 y 2.
 *
 * ⚠️ **El token en claro se enseña una sola vez.** No se guarda en ningún estado
 * que sobreviva a la pantalla: al recargar, el código vuelve a salir con
 * `TU_TOKEN` y, si se perdió, se revoca y se crea otro.
 */
export function McpIntegration({
  organizationId,
  organizationName,
  mcpAllowed,
  canManageOrganization,
  tokens,
  connections,
  endpoint,
}: {
  organizationId: string;
  organizationName: string;
  mcpAllowed: boolean;
  canManageOrganization: boolean;
  /** Los de la persona en **esta** organización. */
  tokens: PersonalTokenView[];
  /** Agentes conectados por OAuth a **esta** organización. */
  connections: McpConnectionView[];
  /** `https://<dominio>/api/mcp`, ya resuelto en el servidor. */
  endpoint: string;
}) {
  const [creado, crear, creando] = useAccion(crearTokenAction, CREAR_TOKEN_INITIAL_STATE);

  return (
    <div className="flex flex-col gap-10">
      {canManageOrganization && (
        <OrgSwitch organizationId={organizationId} mcpAllowed={mcpAllowed} />
      )}

      {mcpAllowed ? (
        <>
          <GuiaOAuth endpoint={endpoint} organizationName={organizationName} />

          {connections.length > 0 && <ConexionesOAuth connections={connections} />}

          <details className="group rounded-xl border border-border">
            <summary className="flex cursor-pointer list-none items-center justify-between gap-4 px-4 py-3 marker:hidden">
              <span className="flex flex-col">
                <span className="font-sans text-sm font-semibold text-text-primary">
                  Avanzado: usar un token personal
                </span>
                <span className="font-sans text-xs text-text-secondary">
                  Para agentes que todavía no saben iniciar sesión por OAuth.
                  {tokens.length > 0 && ` Tienes ${tokens.filter((t) => tokenVivo(t)).length} activos.`}
                </span>
              </span>
              <span aria-hidden="true" className="text-text-secondary transition-transform group-open:rotate-180">
                ▾
              </span>
            </summary>
            <div className="flex flex-col gap-10 border-t border-border p-4">
              <Paso numero={1} titulo="Crea un token">
                <p className="font-sans text-sm text-text-secondary">
                  Es la llave de tu agente. Actúa como tú, solo dentro de {organizationName}.
                </p>
                <CrearToken
                  organizationId={organizationId}
                  enviar={crear}
                  pending={creando}
                  error={creado.error}
                />
              </Paso>

              <Paso numero={2} titulo="Pega el código en tu agente">
                {creado.token ? (
                  <Aviso>
                    Tu token ya va dentro del código.{' '}
                    <strong className="font-semibold">Solo se enseña ahora</strong>: si recargas, el
                    código saldrá sin él.
                  </Aviso>
                ) : (
                  <p className="font-sans text-sm text-text-secondary">
                    Al crear el token, el código de abajo saldrá con él, listo para copiar.
                  </p>
                )}
                <Agentes endpoint={endpoint} token={creado.token} />
              </Paso>

              <Paso numero={3} titulo="Tus tokens">
                <ListaDeTokens tokens={tokens} />
              </Paso>
            </div>
          </details>
        </>
      ) : (
        <div className="rounded-xl border border-border bg-surface-2 p-6">
          <p className="font-sans text-sm font-medium text-text-primary">
            Los agentes están desactivados en {organizationName}
          </p>
          <p className="mt-1 font-sans text-sm text-text-secondary">
            {canManageOrganization
              ? 'Actívalos arriba para que cada miembro pueda crear su token.'
              : 'Lo decide quien administra la organización.'}
          </p>
        </div>
      )}
    </div>
  );
}

/* ─── Piezas de maquetación ────────────────────────────────────────────── */

function Paso({
  numero,
  titulo,
  children,
}: { numero: number; titulo: string; children: ReactNode }) {
  return (
    <section className="grid gap-x-5 gap-y-3 sm:grid-cols-[1.75rem_minmax(0,1fr)]">
      <span
        aria-hidden="true"
        className="hidden h-7 w-7 items-center justify-center rounded-full bg-surface-2 font-sans text-[13px] font-semibold text-text-primary sm:flex"
      >
        {numero}
      </span>
      <div className="flex min-w-0 flex-col gap-4">
        <h2 className="font-sans text-lg font-semibold tracking-tight text-text-primary">
          {titulo}
        </h2>
        {children}
      </div>
    </section>
  );
}

function Aviso({ children }: { children: ReactNode }) {
  return (
    <p className="rounded-lg bg-primary-muted px-4 py-3 font-sans text-sm text-text-primary">
      {children}
    </p>
  );
}

/* ─── El permiso de la organización ────────────────────────────────────── */

function OrgSwitch({
  organizationId,
  mcpAllowed,
}: {
  organizationId: string;
  mcpAllowed: boolean;
}) {
  const [state, enviar, pending] = useAccion(permitirMcpAction, NOTIFICATION_INITIAL_STATE);

  /* `onSubmit` y no `action`: es un formulario de edición, y React 19 resetea
     los de `action` al terminar (CLAUDE.md). */
  function cambiar(evento: FormEvent<HTMLFormElement>) {
    evento.preventDefault();
    const datos = new FormData();
    datos.set('organizationId', organizationId);
    datos.set('mcpAllowed', String(!mcpAllowed));
    enviar(datos);
  }

  return (
    <form
      onSubmit={cambiar}
      className="flex flex-wrap items-center justify-between gap-4 rounded-xl border border-border bg-surface-2 px-4 py-3"
    >
      <div className="flex min-w-0 flex-col gap-0.5">
        <span className="font-sans text-sm font-medium text-text-primary">
          Permitir agentes en la organización
        </span>
        <span className="font-sans text-xs text-text-secondary">
          {mcpAllowed
            ? 'Los miembros pueden conectar su agente. Apagarlo bloquea todos los tokens sin borrarlos.'
            : 'Ningún token funciona ni se puede crear.'}
        </span>
        {state.error && <span className="font-sans text-xs text-error">{state.error}</span>}
      </div>
      <button
        type="submit"
        role="switch"
        aria-checked={mcpAllowed}
        aria-label="Permitir agentes en la organización"
        disabled={pending}
        className={`relative h-6 w-11 shrink-0 rounded-full transition-colors disabled:opacity-50 ${
          mcpAllowed ? 'bg-primary' : 'bg-border-strong'
        }`}
      >
        <span
          className={`absolute top-0.5 h-5 w-5 rounded-full bg-white transition-all ${
            mcpAllowed ? 'left-[22px]' : 'left-0.5'
          }`}
        />
      </button>
    </form>
  );
}

/* ─── Paso 1: crear el token ───────────────────────────────────────────── */

const CADUCIDADES = [
  { value: '30', label: '30 días' },
  { value: '90', label: '90 días' },
  { value: '365', label: '1 año' },
  { value: '0', label: 'Sin caducidad' },
];

type Nivel = 'read' | 'write' | 'delete';

const NIVELES: { id: Nivel; titulo: string; detalle: string }[] = [
  { id: 'read', titulo: 'Solo leer', detalle: 'Consultar proyectos, tareas y documentos.' },
  { id: 'write', titulo: 'Leer y editar', detalle: 'Además crear, mover y comentar.' },
  { id: 'delete', titulo: 'Control total', detalle: 'Además borrar. No se puede deshacer.' },
];

function CrearToken({
  organizationId,
  enviar,
  pending,
  error,
}: {
  organizationId: string;
  enviar: (datos: FormData) => void;
  pending: boolean;
  error: string | null;
}) {
  const [nivel, setNivel] = useState<Nivel>('write');

  /* `action` a propósito: es un alta, y que el formulario se vacíe al crear es
     justo lo que se quiere. */
  return (
    <form action={enviar} className="flex flex-col gap-5">
      <input type="hidden" name="organizationId" value={organizationId} />
      {nivel !== 'read' && <input type="hidden" name="scopes" value="write" />}
      {nivel === 'delete' && <input type="hidden" name="scopes" value="delete" />}

      <div className="grid gap-4 sm:grid-cols-[1fr_12rem]">
        <FloatingLabelInput
          label="Nombre (p. ej. Claude Code del portátil)"
          name="name"
          maxLength={60}
          required
        />
        <FloatingLabelSelect
          label="Caduca en"
          name="expiresInDays"
          options={CADUCIDADES}
          defaultValue="90"
        />
      </div>

      <div role="radiogroup" aria-label="Permisos del agente" className="grid gap-2 sm:grid-cols-3">
        {NIVELES.map((n) => {
          const activo = n.id === nivel;
          return (
            <button
              key={n.id}
              type="button"
              role="radio"
              aria-checked={activo}
              onClick={() => setNivel(n.id)}
              className={`flex flex-col gap-1 rounded-xl border p-3 text-left transition-colors ${
                activo
                  ? 'border-primary bg-primary-muted'
                  : 'border-border hover:border-border-strong hover:bg-surface-2'
              }`}
            >
              <span className="font-sans text-sm font-semibold text-text-primary">{n.titulo}</span>
              <span className="font-sans text-xs leading-snug text-text-secondary">
                {n.detalle}
              </span>
            </button>
          );
        })}
      </div>

      <p className="font-sans text-xs text-text-secondary">
        Lo que haga tu agente queda a tu nombre. Da solo el permiso que necesites.
      </p>

      {error && <p className="font-sans text-sm text-error">{error}</p>}
      <div>
        <Button type="submit" size="sm" disabled={pending}>
          {pending ? 'Creando…' : 'Crear token'}
        </Button>
      </div>
    </form>
  );
}

/* ─── Paso 2: conectar el agente ───────────────────────────────────────── */

interface Agente {
  id: string;
  nombre: string;
  /** Dónde se hace, en una frase. */
  donde: ReactNode;
  /** Lo que se copia. */
  codigo: string;
  /** Cómo saber que funcionó. */
  comprobar: ReactNode;
  /** Cómo cambiar el token o quitar Praxis. */
  quitar: ReactNode;
}

const Mono = ({ children }: { children: ReactNode }) => (
  <code className="font-mono text-text-primary">{children}</code>
);

function agentes(endpoint: string, token: string): Agente[] {
  const cabecera = `Authorization: Bearer ${token}`;
  return [
    {
      id: 'claude-code',
      nombre: 'Claude Code',
      donde: (
        <>
          En tu terminal, en cualquier carpeta. Con <Mono>--scope user</Mono> queda disponible en
          todos tus proyectos.
        </>
      ),
      codigo: `claude mcp add --scope user --transport http praxis ${endpoint} --header "${cabecera}"`,
      comprobar: (
        <>
          Abre Claude Code y escribe <Mono>/mcp</Mono>: «praxis» tiene que salir conectado. Luego
          pídele, por ejemplo, «lista mis proyectos de Praxis».
        </>
      ),
      quitar: (
        <>
          Claude Code no deja añadir otro servidor con el mismo nombre: primero quita el que hay con{' '}
          <Mono>claude mcp remove praxis --scope user</Mono> y después vuelve a pegar el comando de
          arriba con el token nuevo. Si lo añadiste sin <Mono>--scope user</Mono>, quítalo desde la
          misma carpeta con <Mono>claude mcp remove praxis</Mono>.
        </>
      ),
    },
    {
      id: 'codex',
      nombre: 'Codex',
      donde: (
        <>
          En el archivo <Mono>~/.codex/config.toml</Mono> (créalo si no existe) y pega esto al
          final. Lo comparten el CLI de Codex, su extensión para el editor y la app de escritorio.
        </>
      ),
      codigo: `[mcp_servers.praxis]\nurl = "${endpoint}"\nhttp_headers = { "Authorization" = "Bearer ${token}" }`,
      comprobar: (
        <>
          Reinicia Codex y ejecuta <Mono>codex mcp list</Mono>: «praxis» tiene que aparecer. En una
          sesión, <Mono>/mcp</Mono> enseña sus herramientas.
        </>
      ),
      quitar: (
        <>
          Para cambiar el token, edita la línea <Mono>http_headers</Mono> de{' '}
          <Mono>~/.codex/config.toml</Mono>. Para quitar Praxis, ejecuta{' '}
          <Mono>codex mcp remove praxis</Mono> (o borra el bloque <Mono>[mcp_servers.praxis]</Mono>
          ). Reinicia Codex.
        </>
      ),
    },
    {
      id: 'cursor',
      nombre: 'Cursor',
      donde: (
        <>
          En <Mono>~/.cursor/mcp.json</Mono> para todos tus proyectos, o en{' '}
          <Mono>.cursor/mcp.json</Mono> dentro de un proyecto. Si el archivo ya tiene otros
          servidores, añade solo el bloque <Mono>{'"praxis"'}</Mono> dentro de{' '}
          <Mono>mcpServers</Mono>.
        </>
      ),
      codigo: JSON.stringify(
        {
          mcpServers: { praxis: { url: endpoint, headers: { Authorization: `Bearer ${token}` } } },
        },
        null,
        2,
      ),
      comprobar: (
        <>
          En Cursor, <Mono>Settings → MCP</Mono>: «praxis» tiene que salir en verde con sus
          herramientas.
        </>
      ),
      quitar: (
        <>
          Cambia el token en el mismo archivo, o borra el bloque <Mono>{'"praxis"'}</Mono> para
          quitarlo. Cursor lo recarga solo.
        </>
      ),
    },
    {
      id: 'claude-desktop',
      nombre: 'Claude Desktop',
      donde: (
        <>
          En Claude Desktop, <Mono>Configuración → Desarrollador → Editar configuración</Mono>.
          Necesita Node.js instalado. Si ya hay otros servidores, añade solo el bloque{' '}
          <Mono>{'"praxis"'}</Mono>.
        </>
      ),
      codigo: JSON.stringify(
        {
          mcpServers: {
            praxis: {
              command: 'npx',
              args: ['-y', 'mcp-remote', endpoint, '--header', `Authorization:Bearer ${token}`],
            },
          },
        },
        null,
        2,
      ),
      comprobar: (
        <>Cierra Claude Desktop del todo y vuelve a abrirlo: Praxis sale entre tus conectores.</>
      ),
      quitar: (
        <>
          Edita la misma configuración: cambia el token o borra el bloque <Mono>{'"praxis"'}</Mono>,
          y reinicia la app.
        </>
      ),
    },
  ];
}

function Agentes({ endpoint, token }: { endpoint: string; token: string | null }) {
  const lista = agentes(endpoint, token ?? 'TU_TOKEN');
  const [activo, setActivo] = useState(lista[0].id);
  const agente = lista.find((a) => a.id === activo) ?? lista[0];

  return (
    <div className="flex flex-col gap-4">
      <div
        role="tablist"
        aria-label="Agente"
        className="flex w-fit max-w-full flex-wrap gap-1 rounded-lg bg-surface-2 p-1"
      >
        {lista.map((a) => (
          <button
            key={a.id}
            type="button"
            role="tab"
            aria-selected={a.id === activo}
            onClick={() => setActivo(a.id)}
            className={`rounded-md px-3 py-1.5 font-sans text-[13px] transition-colors ${
              a.id === activo
                ? 'bg-surface-3 font-semibold text-text-primary'
                : 'text-text-secondary hover:text-text-primary'
            }`}
          >
            {a.nombre}
          </button>
        ))}
      </div>

      <div role="tabpanel" className="flex flex-col gap-3">
        <p className="font-sans text-sm text-text-secondary">{agente.donde}</p>
        <div className="overflow-hidden rounded-xl border border-border bg-surface-sunken">
          <div className="flex items-center justify-between border-b border-border px-3 py-1.5">
            <span className="font-sans text-xs text-text-secondary">{agente.nombre}</span>
            <Copiar texto={agente.codigo} />
          </div>
          <pre className="overflow-x-auto whitespace-pre-wrap break-all p-3 font-mono text-xs leading-relaxed text-text-primary">
            {agente.codigo}
          </pre>
        </div>
        <details className="group rounded-xl border border-border px-4 py-3">
          <summary className="cursor-pointer list-none font-sans text-sm text-text-primary marker:hidden">
            Comprobar que funciona, cambiar el token o quitarlo
          </summary>
          <div className="mt-3 flex flex-col gap-3">
            <Bloque titulo="Comprueba">{agente.comprobar}</Bloque>
            <Bloque titulo="Cambiar o quitar">{agente.quitar}</Bloque>
          </div>
        </details>
      </div>

      <p className="font-sans text-xs text-text-secondary">
        ¿ChatGPT o Claude en la web? Se conectan con OAuth, que Praxis todavía no ofrece.
      </p>
    </div>
  );
}

function Bloque({ titulo, children }: { titulo: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-1">
      <span className="font-sans text-xs font-semibold text-text-primary">{titulo}</span>
      <p className="font-sans text-sm leading-relaxed text-text-secondary">{children}</p>
    </div>
  );
}

/* ─── Paso 3: la lista ─────────────────────────────────────────────────── */

function ListaDeTokens({ tokens }: { tokens: PersonalTokenView[] }) {
  const vivos = tokens.filter((t) => tokenVivo(t));
  const muertos = tokens.filter((t) => !tokenVivo(t));

  return (
    <div className="flex flex-col gap-3">
      {vivos.length > 0 ? (
        <ul className="flex flex-col divide-y divide-border overflow-hidden rounded-xl border border-border">
          {vivos.map((token) => (
            <TokenFila key={token.id} token={token} />
          ))}
        </ul>
      ) : (
        <p className="font-sans text-sm text-text-secondary">Todavía no tienes ninguno activo.</p>
      )}
      {muertos.length > 0 && (
        <details className="font-sans text-sm text-text-secondary">
          <summary className="cursor-pointer">Revocados o caducados ({muertos.length})</summary>
          <ul className="mt-2 flex flex-col divide-y divide-border overflow-hidden rounded-xl border border-border">
            {muertos.map((token) => (
              <TokenFila key={token.id} token={token} />
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}

const PERMISO: Record<string, string> = { read: 'leer', write: 'editar', delete: 'borrar' };

function fecha(iso: string | null) {
  return iso
    ? new Date(iso).toLocaleDateString('es-MX', {
        day: 'numeric',
        month: 'short',
        year: 'numeric',
      })
    : null;
}

function TokenFila({ token }: { token: PersonalTokenView }) {
  const [state, enviar, pending] = useAccion(revocarTokenAction, NOTIFICATION_INITIAL_STATE);
  const [confirmando, setConfirmando] = useState(false);
  const vivo = tokenVivo(token);

  function revocar(evento: FormEvent<HTMLFormElement>) {
    evento.preventDefault();
    const datos = new FormData();
    datos.set('id', token.id);
    enviar(datos);
  }

  const usado = fecha(token.lastUsedAt);
  const caduca = fecha(token.expiresAt);

  return (
    <li className="flex flex-wrap items-center justify-between gap-4 px-4 py-3">
      <div className="flex flex-col gap-0.5">
        <span className="font-sans text-sm text-text-primary">
          {token.name}{' '}
          <code className="font-mono text-xs text-text-secondary">{token.prefix}…</code>
        </span>
        <span className="font-sans text-xs text-text-secondary">
          Puede {token.scopes.map((s) => PERMISO[s] ?? s).join(', ')}
          {' · '}
          {usado ? `usado el ${usado}` : 'sin usar'}
          {' · '}
          {token.revokedAt
            ? `revocado el ${fecha(token.revokedAt)}`
            : caduca
              ? `${vivo ? 'caduca' : 'caducó'} el ${caduca}`
              : 'no caduca'}
        </span>
        {state.error && <span className="font-sans text-xs text-error">{state.error}</span>}
      </div>

      {vivo && (
        <form onSubmit={revocar} className="flex items-center gap-2">
          {confirmando ? (
            <>
              <span className="font-sans text-xs text-text-secondary">
                Deja de funcionar al instante.
              </span>
              <Button type="submit" variant="danger" size="sm" disabled={pending}>
                {pending ? 'Revocando…' : 'Revocar'}
              </Button>
              <Button type="button" variant="ghost" size="sm" onClick={() => setConfirmando(false)}>
                Cancelar
              </Button>
            </>
          ) : (
            <Button type="button" variant="ghost" size="sm" onClick={() => setConfirmando(true)}>
              Revocar
            </Button>
          )}
        </form>
      )}
    </li>
  );
}

/* ─── Agentes conectados por OAuth ─────────────────────────────────────── */

function ConexionesOAuth({ connections }: { connections: McpConnectionView[] }) {
  return (
    <section className="flex flex-col gap-3">
      <h2 className="font-sans text-lg font-semibold tracking-tight text-text-primary">
        Agentes conectados
      </h2>
      <ul className="flex flex-col divide-y divide-border overflow-hidden rounded-xl border border-border">
        {connections.map((conexion) => (
          <ConexionFila key={conexion.id} conexion={conexion} />
        ))}
      </ul>
    </section>
  );
}

function ConexionFila({ conexion }: { conexion: McpConnectionView }) {
  const [state, enviar, pending] = useAccion(revocarConexionAction, NOTIFICATION_INITIAL_STATE);
  const [confirmando, setConfirmando] = useState(false);
  const usado = fecha(conexion.lastUsedAt);

  function revocar(evento: FormEvent<HTMLFormElement>) {
    evento.preventDefault();
    const datos = new FormData();
    datos.set('id', conexion.id);
    enviar(datos);
  }

  return (
    <li className="flex flex-wrap items-center justify-between gap-4 px-4 py-3">
      <div className="flex flex-col gap-0.5">
        <span className="font-sans text-sm text-text-primary">{conexion.clientName}</span>
        <span className="font-sans text-xs text-text-secondary">
          Puede {conexion.scopes.map((s) => PERMISO[s] ?? s).join(', ')}
          {' · '}
          {usado ? `usado el ${usado}` : 'sin usar'}
          {' · '}
          conectado el {fecha(conexion.createdAt)}
        </span>
        {state.error && <span className="font-sans text-xs text-error">{state.error}</span>}
      </div>
      <form onSubmit={revocar} className="flex items-center gap-2">
        {confirmando ? (
          <>
            <span className="font-sans text-xs text-text-secondary">
              Deja de funcionar al instante.
            </span>
            <Button type="submit" variant="danger" size="sm" disabled={pending}>
              {pending ? 'Revocando…' : 'Revocar'}
            </Button>
            <Button type="button" variant="ghost" size="sm" onClick={() => setConfirmando(false)}>
              Cancelar
            </Button>
          </>
        ) : (
          <Button type="button" variant="ghost" size="sm" onClick={() => setConfirmando(true)}>
            Revocar
          </Button>
        )}
      </form>
    </li>
  );
}

function Copiar({ texto }: { texto: string }) {
  const [copiado, setCopiado] = useState(false);
  return (
    <Button
      type="button"
      variant="ghost"
      size="sm"
      onClick={() => {
        navigator.clipboard
          .writeText(texto)
          .then(() => {
            setCopiado(true);
            setTimeout(() => setCopiado(false), 1500);
          })
          .catch(() => undefined);
      }}
    >
      {copiado ? 'Copiado' : 'Copiar'}
    </Button>
  );
}
