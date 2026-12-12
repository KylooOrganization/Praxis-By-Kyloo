'use client';

import { Button } from '@praxis/commons';
import { useState } from 'react';

export interface ConnectPreview {
  clientName: string;
  email: string;
  organizations: { id: string; name: string; role: string; mcpEnabled: boolean }[];
}

const MENSAJES: Record<string, string> = {
  ACCOUNT_MISMATCH:
    'Este enlace es de otra cuenta de Kyloo. Cierra sesión y vuelve a entrar con la cuenta que usaste al conectar.',
  INVALID_CONNECT_TOKEN: 'El enlace caducó (dura 5 minutos). Vuelve a conectar desde tu agente.',
  MCP_DISABLED: 'Esa organización tiene las integraciones apagadas.',
  KYLOO_UNAVAILABLE: 'Kyloo no responde ahora mismo. Inténtalo de nuevo en un momento.',
  KYLOO_REJECTED: 'Kyloo rechazó cerrar la conexión. Vuelve a conectar desde tu agente.',
};

/**
 * El paso de conexión: entre el login de Kyloo y el consentimiento, la persona elige **con qué
 * organización** trabajará ese agente y **qué podrá hacer**. Lo que se elige aquí viaja con cada
 * llamada del agente (como `connection_id`), no se pregunta otra vez.
 *
 * ⚠️ Leer va siempre; editar y borrar son opcionales y **borrar viene apagado**: es lo único que no
 * se deshace.
 */
export function ConectarCliente({ token, preview }: { token: string; preview: ConnectPreview }) {
  const disponibles = preview.organizations.filter((o) => o.mcpEnabled);
  const [organizationId, setOrganizationId] = useState(disponibles[0]?.id ?? '');
  const [editar, setEditar] = useState(true);
  const [borrar, setBorrar] = useState(false);
  const [enviando, setEnviando] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function autorizar() {
    setEnviando(true);
    setError(null);
    try {
      const respuesta = await fetch('/api/mcp/connect/complete', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          token,
          organizationId,
          scopes: [...(editar ? ['write'] : []), ...(borrar ? ['delete'] : [])],
        }),
      });
      const cuerpo = (await respuesta.json().catch(() => null)) as {
        returnUrl?: string;
        error?: { code?: string; message?: string };
      } | null;
      if (!respuesta.ok || !cuerpo?.returnUrl) {
        setError(
          MENSAJES[cuerpo?.error?.code ?? ''] ?? cuerpo?.error?.message ?? 'No se pudo conectar.',
        );
        setEnviando(false);
        return;
      }
      window.location.assign(cuerpo.returnUrl);
    } catch {
      setError('No se pudo conectar. Revisa tu conexión e inténtalo de nuevo.');
      setEnviando(false);
    }
  }

  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-10">
      <div className="flex flex-col gap-2">
        <h2 className="font-sans font-semibold text-2xl leading-tight text-text-primary">
          Conectar {preview.clientName} a Praxis
        </h2>
        <p className="max-w-xl font-sans text-base text-text-secondary">
          {preview.clientName} actuará como tú ({preview.email}). Elige dónde y qué puede hacer.
        </p>
      </div>

      <fieldset className="flex flex-col gap-3">
        <legend className="pb-1 font-sans text-sm font-semibold text-text-primary">
          Organización
        </legend>
        {preview.organizations.map((org) => (
          <label
            key={org.id}
            className={`flex items-center gap-3 rounded-xl border border-border px-4 py-3 font-sans text-sm ${
              org.mcpEnabled ? 'cursor-pointer' : 'opacity-50'
            }`}
          >
            <input
              type="radio"
              name="organization"
              value={org.id}
              checked={organizationId === org.id}
              disabled={!org.mcpEnabled}
              onChange={() => setOrganizationId(org.id)}
            />
            <span className="flex-1 text-text-primary">{org.name}</span>
            {!org.mcpEnabled && (
              <span className="text-xs text-text-secondary">Integraciones apagadas</span>
            )}
          </label>
        ))}
      </fieldset>

      <fieldset className="flex flex-col gap-3">
        <legend className="pb-1 font-sans text-sm font-semibold text-text-primary">
          Permisos
        </legend>
        <Permiso titulo="Leer" texto="Ver proyectos, tareas y documentos. Siempre incluido." fijo />
        <Permiso
          titulo="Editar"
          texto="Crear y modificar tareas, comentarios y documentos."
          marcado={editar}
          onChange={setEditar}
        />
        <Permiso
          titulo="Borrar"
          texto="Eliminar tareas y documentos. No se puede deshacer."
          marcado={borrar}
          onChange={setBorrar}
        />
        <p className="font-sans text-xs text-text-secondary">
          Dentro de lo que elijas, {preview.clientName} solo ve lo que tu rol en cada proyecto te
          permite. Puedes revocar la conexión cuando quieras desde Integraciones.
        </p>
      </fieldset>

      {error && (
        <p role="alert" className="font-sans text-sm text-error">
          {error}
        </p>
      )}

      <div className="flex flex-wrap items-center gap-x-6 gap-y-3 border-t border-border pt-8">
        <Button type="button" onClick={autorizar} isLoading={enviando} disabled={!organizationId}>
          Autorizar
        </Button>
        <a
          href="/main/integrations"
          className="font-sans text-sm text-text-secondary underline-offset-2 hover:underline"
        >
          Cancelar
        </a>
      </div>
    </div>
  );
}

function Permiso({
  titulo,
  texto,
  marcado = true,
  fijo = false,
  onChange,
}: {
  titulo: string;
  texto: string;
  marcado?: boolean;
  fijo?: boolean;
  onChange?: (valor: boolean) => void;
}) {
  return (
    <label
      className={`flex items-start gap-3 rounded-xl border border-border px-4 py-3 ${fijo ? '' : 'cursor-pointer'}`}
    >
      <input
        type="checkbox"
        className="mt-1"
        checked={marcado}
        disabled={fijo}
        onChange={(e) => onChange?.(e.target.checked)}
      />
      <span className="flex flex-col">
        <span className="font-sans text-sm font-semibold text-text-primary">{titulo}</span>
        <span className="font-sans text-xs text-text-secondary">{texto}</span>
      </span>
    </label>
  );
}
