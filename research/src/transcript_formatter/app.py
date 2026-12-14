"""Ventana sencilla: pegar enlace de YouTube -> documento de Word con párrafos."""
import os
import subprocess
import sys
import threading
import tkinter as tk
from pathlib import Path
from tkinter import messagebox

from . import pipeline

OUT_DIR = Path.home() / "Documents" / "Predicaciones"


def open_file(path: Path):
    if sys.platform.startswith("win"):
        os.startfile(path)  # opens in Word
    elif sys.platform == "darwin":
        subprocess.Popen(["open", path])
    else:
        subprocess.Popen(["xdg-open", path])


def _friendly(m: str) -> str:
    if "párrafos:" in m:
        a, b = m.split("párrafos:")[1].split("frases")[0].strip().split("/")
        return f"Ordenando en párrafos… {int(a) * 100 // int(b)}%"
    if m.startswith("Transcripción"):
        return "Texto descargado. Poniendo puntos y comas…"
    if "Separando" in m:
        return "Ordenando en párrafos… 0%"
    if m.startswith("Listo"):
        return "Guardando documento…"
    return m


def main():
    root = tk.Tk()
    root.title("Predicación a Word")
    root.geometry("660x280")
    big = ("Segoe UI", 14)

    tk.Label(root, text="Pegue aquí el enlace del video de YouTube:", font=big).pack(pady=(20, 6))
    entry = tk.Entry(root, font=big, width=48)
    entry.pack(padx=20)

    def paste(_=None):
        try:
            entry.delete(0, tk.END)
            entry.insert(0, root.clipboard_get().strip())
        except tk.TclError:
            pass

    entry.bind("<Button-3>", paste)  # clic derecho también pega
    status = tk.StringVar(value="")
    btn = tk.Button(root, text="Crear documento", font=("Segoe UI", 16, "bold"),
                    bg="#2e7d32", fg="white", padx=20, pady=6)
    btn.pack(pady=16)
    tk.Label(root, textvariable=status, font=("Segoe UI", 11), wraplength=620).pack()

    def say(msg):
        root.after(0, status.set, msg)

    def work(url):
        try:
            say("Trabajando… puede tardar de 15 a 30 minutos. Puede dejarlo solo.")
            out = pipeline.run(url, OUT_DIR, progress=lambda m: say(_friendly(m)))
            say("¡Listo! Guardado en Documentos › Predicaciones.")
            root.after(0, open_file, out)
        except Exception as e:
            root.after(0, messagebox.showerror, "No se pudo",
                       f"No se pudo crear el documento.\n\n{e}\n\n"
                       "Revise que el enlace sea de YouTube y que haya internet.")
            say("")
        finally:
            root.after(0, lambda: btn.config(state="normal"))

    def start():
        url = entry.get().strip()
        if not url:
            paste()
            url = entry.get().strip()
        if not url:
            return
        btn.config(state="disabled")
        threading.Thread(target=work, args=(url,), daemon=True).start()

    btn.config(command=start)
    root.mainloop()


if __name__ == "__main__":
    main()
