'use client';

import { Button } from '@praxis/commons';
import { type ReactNode, useState } from 'react';

/**
 * La guía de conexión **por OAuth**, que es el camino normal: no hay nada que
 * crear ni que pegar salvo la dirección del servidor. El cliente abre una
 * ventana de Kyloo Accounts, la persona inicia sesión y autoriza, y el agente
 * queda conectado con sus permisos.
 *
 * El token personal (la vía manual) vive aparte, plegado como «Avanzado», para
 * los clientes que todavía no saben hacer OAuth.
 */

const Mono = ({ children }: { children: ReactNode }) => (
  <code className="rounded-md border border-border bg-surface-2 px-1.5 py-0.5 font-mono text-[0.85em] text-text-primary">
    {children}
  </code>
);

interface Cliente {
  id: string;
  nombre: string;
  pasos: ReactNode[];
  /** Algo que copiar, si el cliente lo pide como comando o archivo. */
  codigo?: string;
}

function clientes(endpoint: string): Cliente[] {
  return [
    {
      id: 'claude',
      nombre: 'Claude',
      pasos: [
        <>
          Abre <Mono>Configuración → Conectores</Mono> en Claude (web o escritorio).
        </>,
        <>
          Pulsa <Mono>Añadir conector personalizado</Mono>, ponle el nombre «Praxis» y pega la
          dirección de arriba.
        </>,
        <>
          Pulsa <Mono>Conectar</Mono>: se abrirá Kyloo para que inicies sesión y autorices.
        </>,
      ],
    },
    {
      id: 'chatgpt',
      nombre: 'ChatGPT',
      pasos: [
        <>
          Entra en <Mono>Ajustes → Conectores</Mono> y activa el modo desarrollador si te lo pide.
        </>,
        <>
          Crea un conector nuevo: nombre «Praxis», la dirección de arriba y autenticación{' '}
          <Mono>OAuth</Mono>.
        </>,
        <>Pulsa crear: ChatGPT abrirá Kyloo para que inicies sesión y autorices.</>,
      ],
    },
    {
      id: 'claude-code',
      nombre: 'Claude Code',
      codigo: `claude mcp add --scope user --transport http praxis ${endpoint}`,
      pasos: [
        <>Ejecuta el comando de abajo en tu terminal.</>,
        <>
          Abre Claude Code, escribe <Mono>/mcp</Mono>, elige «praxis» y pulsa{' '}
          <Mono>Authenticate</Mono>.
        </>,
        <>Se abrirá Kyloo en el navegador: inicia sesión y autoriza.</>,
      ],
    },
    {
      id: 'cursor',
      nombre: 'Cursor',
      codigo: JSON.stringify({ mcpServers: { praxis: { url: endpoint } } }, null, 2),
      pasos: [
        <>
          Añade el bloque de abajo a <Mono>~/.cursor/mcp.json</Mono> (si ya hay otros servidores,
          solo el bloque «praxis»).
        </>,
        <>
          En <Mono>Settings → MCP</Mono> pulsa <Mono>Connect</Mono> junto a «praxis».
        </>,
        <>Se abrirá Kyloo en el navegador: inicia sesión y autoriza.</>,
      ],
    },
    {
      id: 'codex',
      nombre: 'Codex',
      codigo: `codex mcp add praxis --url ${endpoint}\ncodex mcp login praxis`,
      pasos: [
        <>Ejecuta los dos comandos de abajo en tu terminal.</>,
        <>Se abrirá Kyloo en el navegador: inicia sesión y autoriza.</>,
      ],
    },
  ];
}

export function GuiaOAuth({
  endpoint,
  organizationName,
}: {
  endpoint: string;
  organizationName: string;
}) {
  const lista = clientes(endpoint);
  const [activo, setActivo] = useState(lista[0].id);
  const cliente = lista.find((c) => c.id === activo) ?? lista[0];

  return (
    <div className="flex flex-col gap-8">
      <Paso numero={1} titulo="Copia la dirección de Praxis">
        <p className="font-sans text-sm text-text-secondary">
          Es la misma para todos los agentes. No lleva ninguna clave dentro.
        </p>
        <Bloque etiqueta="Dirección del servidor MCP" texto={endpoint} />
      </Paso>

      <Paso numero={2} titulo="Añádela en tu agente">
        <div
          role="tablist"
          aria-label="Agente"
          className="flex w-fit max-w-full flex-wrap gap-1 rounded-lg bg-surface-2 p-1"
        >
          {lista.map((c) => (
            <button
              key={c.id}
              type="button"
              role="tab"
              aria-selected={c.id === activo}
              onClick={() => setActivo(c.id)}
              className={`rounded-md px-3 py-1.5 font-sans text-[13px] transition-colors ${
                c.id === activo
                  ? 'bg-surface-3 font-semibold text-text-primary'
                  : 'text-text-secondary hover:text-text-primary'
              }`}
            >
              {c.nombre}
            </button>
          ))}
        </div>

        <div role="tabpanel" className="flex flex-col gap-3">
          <ol className="flex flex-col gap-2">
            {cliente.pasos.map((paso, i) => (
              <li
                key={`${cliente.id}-${i}`}
                className="flex gap-3 font-sans text-sm leading-relaxed text-text-primary"
              >
                <span className="mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-surface-2 font-sans text-[11px] font-semibold text-text-secondary">
                  {i + 1}
                </span>
                <span className="min-w-0">{paso}</span>
              </li>
            ))}
          </ol>
          {cliente.codigo && <Bloque etiqueta={cliente.nombre} texto={cliente.codigo} />}
        </div>
      </Paso>

      <Paso numero={3} titulo="Inicia sesión con Kyloo y autoriza">
        <p className="font-sans text-sm text-text-secondary">
          Kyloo Accounts te pedirá confirmar quién eres y qué puede hacer el agente: leer, editar o
          borrar. Al aceptar, el agente trabaja como tú dentro de {organizationName} y vuelve solo a
          tu aplicación. No hay token que guardar.
        </p>
        <p className="font-sans text-sm text-text-secondary">
          Para probarlo, pídele: «lista mis proyectos de Praxis».
        </p>
      </Paso>
    </div>
  );
}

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
      <div className="flex min-w-0 flex-col gap-3">
        <h2 className="font-sans text-lg font-semibold tracking-tight text-text-primary">
          {titulo}
        </h2>
        {children}
      </div>
    </section>
  );
}

function Bloque({ etiqueta, texto }: { etiqueta: string; texto: string }) {
  const [copiado, setCopiado] = useState(false);
  return (
    <div className="overflow-hidden rounded-xl border border-border bg-surface-sunken">
      <div className="flex items-center justify-between border-b border-border px-3 py-1.5">
        <span className="font-sans text-xs text-text-secondary">{etiqueta}</span>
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
      </div>
      <pre className="overflow-x-auto whitespace-pre-wrap break-all p-3 font-mono text-xs leading-relaxed text-text-primary">
        {texto}
      </pre>
    </div>
  );
}
