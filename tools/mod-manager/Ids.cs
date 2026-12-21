using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.IO;
using System.Web.Script.Serialization;
using P=System.IO.Path;
partial class Manager{
 static IEnumerable<string> Ids(string rel,string path){
  if(!Eq(P.GetExtension(rel),".json"))yield break;
  var category=P.GetFileName(P.GetDirectoryName(rel)).ToLowerInvariant();
  if(category!="quest"&&category!="item")yield break;
  string key=category=="quest"?"quest_id":"id";
  var obj=new JavaScriptSerializer().DeserializeObject(File.ReadAllText(path));
  var map=obj as Dictionary<string,object>;
  if(map!=null&&map.ContainsKey(category+"s"))obj=map[category+"s"];
  foreach(object value in (obj as object[]??new[]{obj})){
   var row=value as Dictionary<string,object>;
   if(row!=null&&row.ContainsKey(key))yield return category+" "+row[key];
  }
 }
 void CheckIds(List<SourceFile> incoming){
  var ids=new Dictionary<string,string>(CI);
  foreach(var f in incoming)foreach(var key in Ids(f.rel,f.temp)){
   Need(!ids.ContainsKey(key),"包内编号重复 "+key);ids.Add(key,f.rel);
  }
  if(ids.Count==0)return;
  var folders=mode==0?Directory.GetDirectories(roots[0]):new[]{roots[1]};
  foreach(var dir in folders)foreach(string cat in new[]{"quest","item"}){
   var table=P.Combine(dir,@"romfs\nativeNX\table",cat);
   if(!Directory.Exists(table))continue;
   foreach(string p in Directory.GetFiles(table,"*.json",SearchOption.TopDirectoryOnly)){
    var rel=p.Substring(dir.Length+1);
    foreach(string id in Ids(rel,p))Need(!ids.ContainsKey(id)||Eq(ids[id],rel),"编号冲突 "+id+" / "+p);
   }
  }
 }
}
