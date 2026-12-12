'use client';

import { updateProfileAction } from '@/app/(privado)/main/profile/actions';
import { Avatar, SelectorDeTema, useEsMovil } from '@praxis/commons';
import { Loader2, LogOut, Mail } from 'lucide-react';
import { useRouter } from 'next/navigation';
import { useState } from 'react';
import { PresencePicker } from '../PresencePicker';

export interface PerfilEnBarraProps {
  nombre: string;
  email: string;
  avatarSrc: string | null;
  presencia: string;
  initialName: string;
}

const CAMPO =
  'min-h-9 w-full rounded-lg bg-white/5 px-2.5 font-sans text-[13px] text-white ring-1 ring-inset ring-white/10 placeholder:text-text-secondary focus:outline-none focus:ring-white/35 disabled:opacity-60';

/* En móvil, 16 px: con menos, Safari amplía la página al enfocar el campo. */
const CAMPO_MOVIL =
  'min-h-11 w-full rounded-xl bg-white/5 px-3.5 font-sans text-base text-white ring-1 ring-inset ring-white/10 placeholder:text-text-secondary focus:outline-none focus:ring-white/35 disabled:opacity-60';

const FILA =
  'flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left font-sans text-[13px] font-medium transition-colors';

/**
 * El perfil, como flotante sobre la tarjeta de usuario (ver `PerfilFlotante` en
 * `AppShell`). Solo lo que se usa a diario:
 *
 * - **la foto**, que es la de tu cuenta de Kyloo o de Google;
 * - **tu nombre**, que lleva «Guardar» solo cuando hay algo que guardar;
 * - **el correo**, a la vista y sin poder tocarse: es la identidad de la cuenta;
 * - **el estado** y **cerrar sesión**.
 *
 * Ya no hay portada, biografía, ubicación ni «Eliminar mi cuenta» aquí: borrar una
 * cuenta no es algo que deba estar a un clic de la barra de cada día.
 *
 * ## En móvil es la cabeza de la pantalla «Tú»
 *
 * Desde M8 de `docs/PLAN-MOVIL.md` «Tú» es una pantalla y no una hoja, y el
 * dueño la quiere sin desplegables: el estado sale con sus opciones a la vista
 * y los campos y botones crecen al tamaño del dedo. «Cerrar sesión» no va aquí
 * sino al final de la pantalla, debajo de organización y ajustes, que es
 * donde lo busca quien usa apps. En escritorio no cambia nada.
 */
export function PerfilEnBarra({
  nombre,
  email,
  avatarSrc,
  presencia,
  initialName,
}: PerfilEnBarraProps) {
  const router = useRouter();
  const esMovil = useEsMovil();
  const [name, setName] = useState(initialName);
  /* Lo último guardado: con él se sabe si hay cambios sin tener que esperar al servidor. */
  const [guardado, setGuardado] = useState(initialName);
  const [guardando, setGuardando] = useState(false);
  const [saliendo, setSaliendo] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const etiqueta = nombre.trim() || email;
  const hayCambios = name.trim() !== guardado.trim();

  async function guardarNombre() {
    if (!hayCambios || guardando) return;
    const formData = new FormData();
    formData.set('name', name.trim());
    setGuardando(true);
    setError(null);
    const res = await updateProfileAction({ error: null, savedName: null }, formData);
    setGuardando(false);
    if (res.error) {
      setError(res.error);
      return;
    }
    setGuardado(name.trim());
    router.refresh();
  }

  async function cerrarSesion() {
    setSaliendo(true);
    try {
      await fetch('/api/auth/logout', { method: 'POST' });
    } catch {
      /* Aunque falle, se sale igual: las cookies caducan solas. */
    }
    window.location.assign('/');
  }

  return (
    <div
      className={
        esMovil
          ? 'flex flex-col gap-4'
          : 'flex max-h-[calc(100dvh-7rem)] flex-col gap-3 overflow-y-auto p-3 scrollbar-none'
      }
    >
      {/* ── Foto y quién eres ───────────────────────────────────── */}
      <div className="flex items-center gap-3">
        <div className="relative shrink-0">
          <Avatar label={etiqueta} mine size="xl" src={avatarSrc} />
        </div>
        <div className="flex min-w-0 flex-1 flex-col gap-1.5">
          <p
            className={`truncate font-sans font-semibold leading-tight text-white ${
              esMovil ? 'text-[18px]' : 'text-[14px]'
            }`}
          >
            {nombre.trim() || 'Sin nombre'}
          </p>
          <p
            className={`flex items-center gap-1.5 font-sans text-text-secondary ${
              esMovil ? 'text-[13px]' : 'text-[12px]'
            }`}
            title="El correo no se puede cambiar"
          >
            <Mail className="h-3 w-3 shrink-0" aria-hidden="true" />
            <span className="truncate">{email}</span>
          </p>
        </div>
      </div>

      {/* ── Nombre y apellidos ──────────────────────────────────── */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void guardarNombre();
        }}
        className="flex flex-col gap-1.5"
      >
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="Nombre"
          aria-label="Nombre"
          maxLength={80}
          disabled={guardando}
          className={esMovil ? CAMPO_MOVIL : CAMPO}
        />
        {/* El botón solo existe cuando hay algo que guardar, y crece en vez de aparecer de golpe. */}
        <div
          className={`grid transition-[grid-template-rows,opacity] duration-200 motion-reduce:transition-none ${
            hayCambios ? 'grid-rows-[1fr] opacity-100' : 'grid-rows-[0fr] opacity-0'
          }`}
        >
          <div className="min-h-0 overflow-hidden">
            <button
              type="submit"
              disabled={!hayCambios || guardando}
              tabIndex={hayCambios ? 0 : -1}
              className={`mt-0.5 flex w-full items-center justify-center gap-1.5 bg-white font-sans font-semibold text-black transition-opacity hover:opacity-90 disabled:opacity-60 ${
                esMovil ? 'min-h-11 rounded-xl text-[14px]' : 'min-h-8 rounded-lg text-[12px]'
              }`}
            >
              {guardando && <Loader2 className="h-3 w-3 animate-spin" aria-hidden="true" />}
              Guardar cambios
            </button>
          </div>
        </div>
      </form>

      {error && (
        <p role="alert" className="font-sans text-[11px] leading-snug text-error">
          {error}
        </p>
      )}

      {/* ── Tu estado ───────────────────────────────────────────── */}
      {esMovil ? (
        <section aria-label="Tu estado" className="mt-2 flex flex-col gap-2">
          <h3 className="px-4 font-sans text-[13px] font-medium text-text-secondary">Tu estado</h3>
          <PresencePicker inicial={presencia} estatico />
        </section>
      ) : (
        <div className="border-t border-border pt-2">
          <PresencePicker inicial={presencia} />
        </div>
      )}

      {/* ── La cuenta ─────────────────────────────────────────────
          En móvil va al final de la pantalla «Tú»: ver la cabecera. */}
      <div className={esMovil ? 'hidden' : 'flex items-center gap-1.5 border-t border-border pt-2'}>
        {/* «Cerrar sesión» ocupaba toda la fila para una frase corta: se queda con lo que
            necesita y comparte la línea con el selector de tema. */}
        <button
          type="button"
          onClick={() => void cerrarSesion()}
          disabled={saliendo}
          className={`${FILA} w-auto min-w-0 flex-1 text-text-primary hover:bg-white/5 hover:text-white disabled:opacity-60`}
        >
          <LogOut className="h-4 w-4 shrink-0 text-text-secondary" aria-hidden="true" />
          <span className="truncate">{saliendo ? 'Saliendo…' : 'Cerrar sesión'}</span>
        </button>
        <SelectorDeTema />
      </div>
    </div>
  );
}
