"""Reusable Rows widget from MHF equipment_workshop/quest_ui.py. No MHF data dependencies."""
import copy
import tkinter as tk
from tkinter import ttk,messagebox

class Rows(ttk.Frame):
    def __init__(self,parent,columns,types,add_remove=True,height=9,named=(),readonly=()):
        super().__init__(parent)
        self.types=types;self.rows=[];self.vars=[];self.widgets=[];self.named=set(named)
        self.options=lambda col,row: None
        self.tree=ttk.Treeview(self,columns=list(range(len(columns))),show='headings',height=height,selectmode='browse')
        for i,label in enumerate(columns):
            self.tree.heading(i,text=label);self.tree.column(i,width=140 if i in named else 65,minwidth=42)
        self.tree.pack(fill='both',expand=True)
        fields=ttk.Frame(self);fields.pack(fill='x',pady=6)
        for i,label in enumerate(columns):
            ttk.Label(fields,text=label).grid(row=0,column=i,sticky='w')
            var=tk.StringVar();self.vars.append(var)
            if i in named:
                widget=ttk.Combobox(fields,textvariable=var,width=15,postcommand=lambda col=i:self.suggest(col))
                widget.bind('<<ComboboxSelected>>',lambda _,col=i:self.dependent(col))
                widget.bind('<KeyRelease>',lambda _,col=i:self.suggest(col))
            else:
                widget=ttk.Entry(fields,textvariable=var,width=7,state='readonly' if i in readonly else 'normal')
            self.widgets.append(widget);widget.grid(row=1,column=i,sticky='ew',padx=2);fields.columnconfigure(i,weight=1)
        buttons=ttk.Frame(self);buttons.pack(fill='x')
        ttk.Button(buttons,text='更新选中行',command=lambda:self.change(False)).pack(side='left')
        if add_remove:
            ttk.Button(buttons,text='添加一行',command=lambda:self.change(True)).pack(side='left',padx=5)
            ttk.Button(buttons,text='删除选中行',command=self.remove).pack(side='left')
        self.tree.bind('<<TreeviewSelect>>',self.selected)

    def display(self,row):
        result=[]
        for col,value in enumerate(row):
            choices=self.options(col,row)
            result.append(choices.show(value) if choices is not None else value)
        return result

    def fill(self,rows):
        self.rows=copy.deepcopy(rows);self.tree.delete(*self.tree.get_children())
        for i,row in enumerate(self.rows):self.tree.insert('','end',iid=str(i),values=self.display(row))
        if rows:self.tree.selection_set('0');self.selected()
        else:
            for var in self.vars:var.set('')

    def selected(self,_=None):
        selection=self.tree.selection()
        if selection:
            for var,value in zip(self.vars,self.display(self.rows[int(selection[0])])):var.set(value)

    def previous(self):
        selection=self.tree.selection()
        return self.rows[int(selection[0])] if selection else [None]*len(self.types)

    def parse(self,stop):
        old=self.previous();row=old.copy()
        for col in range(stop):
            choices=self.options(col,row);value=self.vars[col].get()
            row[col]=choices.parse(value,old[col]) if choices is not None else self.types[col](value)
        return row

    def suggest(self,col):
        try:row=self.parse(col)
        except ValueError:return
        choices=self.options(col,row)
        query=self.vars[col].get()
        values=choices.matches('' if query in choices.keys or query==choices.missing else query) if choices else []
        self.widgets[col].configure(values=values)

    def dependent(self,col):
        # Changing an objective can switch its target from a monster to an item.
        if getattr(self,'has_dependencies',False):
            for i in sorted(n for n in self.named if n>col):
                self.vars[i].set('')
                try:
                    choices=self.options(i,self.parse(i))
                    if choices is not None and choices.keys:self.vars[i].set(next(iter(choices.keys)))
                    elif choices is None:self.vars[i].set('1')
                except ValueError:pass

    def change(self,add):
        try:
            if not add and not self.tree.selection():raise ValueError('请先选中一行。')
            row=self.parse(len(self.types))
            index=len(self.rows) if add else int(self.tree.selection()[0])
            rows=copy.deepcopy(self.rows)
            if add:rows.append(row)
            else:rows[index]=row
            self.fill(rows);self.tree.selection_set(str(index));self.tree.see(str(index));self.selected()
        except ValueError as exc:messagebox.showerror('无法更新',str(exc),parent=self)

    def remove(self):
        if self.tree.selection():
            rows=copy.deepcopy(self.rows);rows.pop(int(self.tree.selection()[0]));self.fill(rows)
