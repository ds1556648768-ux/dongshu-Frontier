// Included in the isolated copy of the upstream particle compiler.
impl Compiler {
    pub fn held_layer(&mut self,j:&serde_json::Value)->Result<Vec<u8>>{
        let mut layer=Layer::legacy(serde_json::from_value(j["mesh"].clone())?,serde_json::from_value(j["ticks"].clone())?);
        layer.frames_per_second=30.;
        layer.delay=serde_json::from_value(j["wait"].clone())?;
        layer.count=serde_json::from_value(j["count"].clone())?;
        layer.scale=serde_json::from_value(j["scale"].clone())?;
        layer.scale_range=serde_json::from_value(j["random"].clone())?;
        layer.rotation_range=serde_json::from_value(j["rotation_range"].clone())?;
        layer.rotation=serde_json::from_value(j["rotation"].clone())?;
        layer.position=serde_json::from_value(j["position"].clone())?;
        layer.spread=serde_json::from_value(j["spread"].clone())?;
        layer.soft_particle=serde_json::from_value(j["soft"].clone())?;
        layer.shared_scale=serde_json::from_value(j["shared"].clone())?;
        layer.blend=Blend::from_frontier(serde_json::from_value(j["blend"].clone())?);
        layer.facing=Facing::from_frontier(serde_json::from_value(j["flags"].clone())?);
        layer.draw_flags=serde_json::from_value(j["draw_flags"].clone())?;
        layer.uv_speed=serde_json::from_value(j["uv_speed"].clone())?;
        layer.color=serde_json::from_value(j["color"].clone())?;
        layer.rotation_order=EulerOrder::LocalXyz;
        layer.pulse=true;
        ensure!(self.namespace.starts_with("frontier_") && self.namespace.len()+16<34,"private path too long");
        self.with_native_delay(|compiler|compiler.add_layer(layer))?;
        let mut data=self.assets.last().unwrap().data.clone();
        let model=48+(word(&data,52)>>8) as usize;
        ensure!(data[model+80..model+114].contains(&0),"model suffix occupied");
        data[model+116..model+119].copy_from_slice(b"FZR");
        data[model+119]|=128;
        Ok(data)
    }
}
