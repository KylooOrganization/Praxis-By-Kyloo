-- Una respuesta escrita dentro del panel de un hilo no fluye por la conversación general.
alter table chat_messages add column in_thread boolean not null default false;
